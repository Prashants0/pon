//! Tokens to a syntax tree held in flat arenas.
use crate::item::{check_binding, prim, skip_group, text, unexpected};
use crate::marks;
use crate::lex::{self, Lexer, T};
use crate::list::{List, reused};
use crate::modules::Space;
use crate::names::Import;
use crate::scan::insert;
use crate::{Prim, Type, diag, diag_fix};
use crate::consts::Tree;
use std::sync::Arc;
use tovi_ir::{Diag, Fix};

mod grammar;
mod group;
mod pattern;
mod strip;
pub use strip::{clearer, stripped, stripped_made};
use strip::Place;
pub use pattern::*;

pub const NONE: u32 = u32::MAX;

/// What a node is, and what its fields hold. `start..end` includes any
/// parentheses around the expression, as in rustc's spans. A node comes after
/// all the nodes inside it, and after everything before it in the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum K {
    /// Something already reported.
    Err,
    /// The checker knows the type of this node already, and has kept it elsewhere.
    Done,
    Unit,
    /// Value in `a` (low) and `b` (high); `op` is the suffix type or `NO_TY`.
    Lit,
    /// Bits in `a` and `b`; `op` as for Lit.
    Float,
    /// Value in `a`. `op` may be `IS_DEBUG` or `IF_DEBUG`.
    Bool,
    /// Value in `a`.
    Char,
    /// `strs[a]`
    Str,
    /// Bits of a named constant in `a` and `b`. Only the checker makes these.
    Const,
    /// The value `trees[a]`, for constants of other types, and for `b".."`, which has `b` bytes. `op` is 1 for a
    /// reference to a `static` that can change. For a constant, `c` is its SymId.
    Table,
    /// The value of a parameter such as `const N: usize`, and as for Const. `op` is 1 if it is not known yet.
    Number,
    /// Name at `a..b` with hash `c`. The checker sets `c` to the declaration,
    /// and `op` to `PASS` flags for an argument that is itself a reference.
    Path,
    /// `Type::NAME`; `a` is a `Name` in `extra`. The checker sets `c` to the SymId.
    Long,
    Not,
    Neg,
    /// `op` is an index into BinOp, or 10 + an index into CmpOp.
    Bin,
    /// Comparison of anything but two scalars; like Bin. Only the checker makes these.
    Same,
    /// `a + b` on a String; like Bin. Only the checker makes these.
    Concat,
    And,
    Or,
    /// `a` is a Path, Field, Index or Deref.
    Assign,
    /// The same; `op` is an index into BinOp.
    AssignOp,
    /// `a as op`. With `op` BIG_TY it is `types[b]`, a pointer to a function, and `_` with NO_TY, for which
    /// the checker sets the type.
    Cast,
    /// `extra[b..b+c]` are the arguments, and a `Name` stands before them.
    /// The checker sets `a` to the SymId. With `op` TYPED it is a
    /// `name::<..>(x)`, and after them comes the index of the first type and how many there are.
    Call,
    /// `a.name(..)`, otherwise like Call. The checker sets `op` to a `method`
    /// number and `extra[b-1]` to the SymId. Of the `Name`, the first two words are the types
    /// written in `name::<..>`: an index into `types`, and how many.
    Method,
    /// `|a, b| body`: `extra[a]` is how many parameters there are, then follow the type of the result
    /// as `op` and index, as for Let, and for each parameter the start, end and hash of its name, its
    /// type in the same way, and its flags. `b` is the body, and `op` is 1 with `move`. The checker sets
    /// `c` to the number of the closure.
    Closure,
    /// The closure `a`, which keeps nothing, as a pointer to its function. Only the checker makes these.
    Point,
    /// The reference or `Box` `a` as one to a `dyn`, with the table of its type. Only the checker makes these.
    Object,
    /// `a(..)`, where `a` is a value: the arguments are `extra[b..b+c]`.
    Invoke,
    /// `Name { field: value, .. }`: `a` is a `Name` in `extra`, followed by `b` times
    /// the field's start, end and hash, and the value. The checker replaces the
    /// hash by the field's number, and sets `c` to that of the variant, if it is one. Before, `extra[c]` is the
    /// first of the type arguments in `types` and `extra[c+1]` how many there are, or `c` is NONE.
    Struct,
    /// Elements `extra[a..a+b]`. `op` is `VEC` for `vec![..]`.
    Array,
    /// `(a, b)`, as for Array.
    Tuple,
    /// `None`, perhaps with the written type `op`, as for Let; `a` is its index in `types`.
    Nothing,
    /// `Some(x)`, `Type::Name(x)` or `Type::Name`: the values `extra[a..a+b]`, and the variant's
    /// number `c`. Only the checker makes these.
    Variant,
    /// `[a; b]`, and `op` as for Array.
    Repeat,
    /// `Vec::new()` and the like; `op` is a `make` number, `a` the argument or NONE.
    /// Only the checker makes these.
    Make,
    /// `a.name`, the name being at `b..c`. The checker sets `b` to the field's number.
    Field,
    /// `a[b]`
    Index,
    /// `a[b..c]`, either of which may be NONE; `op` is a `range` number.
    Part,
    /// `a..b`, as in Part.
    Range,
    /// `*a`. With LENT, `a` is the generated Deref call and `b` its implicit borrow.
    Deref,
    /// `&a`; `op` is `PASS_MUT` for `&mut`. The checker adds other `PASS` flags.
    Ref,
    /// Statements `extra[a..a+b]`, tail `c` or NONE.
    Block,
    /// Condition, then-block, else-node or NONE.
    If,
    /// Condition, body.
    While,
    /// `let p = x` as a condition: the pattern `a` and the value `b`.
    Is,
    /// The value `a`, and `c` times a pattern, a condition or NONE, and an expression from
    /// `extra[b]` on.
    Match,
    /// `extra[a..a+8]` is the variable's start, end and hash, then the end of the
    /// range, then start, end, hash and flags of the first variable of `(i, x)`; the start
    /// is NONE if there is none. `b` is the start of the range, or what else is looped
    /// over; `c` the body. `op` is a `range` number. The checker sets each hash to the
    /// declaration, and the end of a range that is none to an index into its `heads`.
    For,
    Loop,
    /// Value or NONE, and how many loops there are between this and the one it leaves. `op` is 1 if a label says which.
    Break,
    /// The same without a value.
    Continue,
    /// Value or NONE.
    Return,
    /// `extra[a..a+4]` is the name's start, end and hash, and an index into
    /// `types`; `b` the value or NONE; `op` the written type, `NO_TY` or
    /// `BIG_TY`. The checker sets `c` to the declaration.
    Let,
    /// `let` with a pattern, `extra[a]`. `extra[a+1]`, `op` and `b` are type and value as for Let;
    /// `c` is the block after `else`, or NONE.
    Bind,
    /// `a?`
    Try,
    /// `extra[a..a+b]` are the arguments in evaluation order, then follow `c`
    /// pieces: `STR | string index`, or a position in the arguments plus the index
    /// of the format in `specs` shifted by `SPEC`. `op` is a `print` number.
    Print,
    /// Condition, a Print with the message or else NONE, `c` message.
    Assert,
    /// `op` is the comparison that must hold; operands; a Print with a message, or NONE.
    AssertCmp,
    /// `c` message.
    Panic,
    /// `std::process::exit(a)` or `abort()` with a = NONE. Only the checker makes these.
    Exit,
    /// An operation on memory, for the library only. When `op` is zero, `a` indexes
    /// `library::RAW`, and `extra[b..b+c]` are the arguments.
    Raw,
}

/// Words in `extra` that make up a name: start and end of what stands before
/// the last `::` (both 0 if nothing does), then start, end and hash of the rest.
pub const NAME: usize = 5;
/// Instead of an end: what stands before the `::` is a type, and the start is its index in `types`.
pub const IN_TYPES: u32 = NONE;
/// Words for each parameter of a closure.
pub const CLOSED_PARAM: usize = 6;

/// How a reference is passed: may be written through.
pub const PASS_MUT: u8 = 1;
/// The callee wants a slice.
pub const PASS_SLICE: u8 = 2;
/// Set on a Path that is a reference being passed on.
pub const PASS_ON: u8 = 4;
/// Set on a Ref: the temporary value that it borrows lasts as long as the variable.
pub const LASTS: u8 = 8;
/// The same, but it is only made in some cases, and would have to be freed only then.
pub const SOMETIMES: u8 = 16;
/// The same: it borrows the receiver of a method, which may be used until the call begins.
pub const LENT: u8 = 32;
/// The same, but it is part of the value of a constant, so it is never gone.
pub const FOREVER: u8 = 64;

/// What `Node::op` means for a For, Range or Part.
/// `Node::op` of a Raw that only the generic part of the library has.
pub mod special {
    pub const ORDER: u8 = 200; pub const TOTAL: u8 = 201; pub const DEFAULT: u8 = 202; pub const CLONED: u8 = 203;
    /// The size of a type, but at least 1, so that addresses can count what has none.
    pub const STEP: u8 = 204;
    /// The address that a reference holds.
    pub const ADDRESS: u8 = 205;
    /// The other word of a wide reference, or 0.
    pub const EXTENT: u8 = 218;
    /// The reference with this address, and number of elements if it needs one.
    pub const REFER: u8 = 206;
    /// The value at an address, which then no longer belongs to that place; and to put one there.
    pub const READ: u8 = 207;
    pub const WRITE: u8 = 208;
    /// A value of a type that owns nothing yet, to be filled.
    pub const BLANK: u8 = 209;
    /// The same, of which every byte is 0.
    pub const ZEROED: u8 = 210;
    /// The bytes of a value from one address to another. Which of the two owns it then is up to the caller.
    pub const COPY: u8 = 211;
    /// The `Ordering` for -1, 0 or 1.
    pub const ORDERING: u8 = 212;
    /// Write a value as a `Formatter` says, like `{}` or `{:?}`.
    pub const SHOWN: u8 = 213;
    pub const SHOWN_DEBUG: u8 = 214;
    /// Give a value to a `Hasher`.
    pub const HASHED: u8 = 215;
    /// Free what a number of values from an address on own.
    pub const DROPPED: u8 = 216;
    /// Free what is in a `Box`, but not its memory.
    pub const EMPTIED: u8 = 217;
    /// Fixed array width for flattened iterators, usize::MAX - 1 for an `Option` or `Result`, or usize::MAX for a variable width.
    pub const ARRAY_LENGTH: u8 = 219;
    /// `Types::iterator_kind`.
    pub const KIND_OF: u8 = 220;
    /// A number that only this type has; address and length of the name that Rust gives it. See `type_text`.
    pub const TYPE_KEY: u8 = 197;
    /// What rustc says of how large a type is and how it is aligned, and the size as far as it is known. See `sizes`.
    pub const SIZE_OF: u8 = 194;
    pub const ALIGN_OF: u8 = 195;
    pub const ROOM_OF: u8 = 196;
    /// The size of an element, where the room of its list is told. Of single bytes that may come from text, for which there is not the same room as in Rust.
    pub const SURE_ROOM: u8 = 193;
    pub const TYPE_NAME: u8 = 198;
    pub const TYPE_NAME_LEN: u8 = 199;
    /// Consume a value without running its destructor.
    pub const FORGET: u8 = 221;
    /// Read the discriminant value of an enum reference, or 0 for non-enums.
    pub const DISCRIM: u8 = 222;
    pub const ATOMIC: u8 = 223;
    pub const ATOMICS: &[(&[u8], tovi_ir::AtomicOp)] = {
        use tovi_ir::AtomicOp::*;
        &[(b"load", Load), (b"store", Store), (b"cas", CompareExchange), (b"swap", Swap),
          (b"add", Add), (b"sub", Sub), (b"and", And), (b"or", Or), (b"xor", Xor),
          (b"nand", Nand), (b"min", Min), (b"max", Max), (b"fence", Fence), (b"compiler_fence", CompilerFence)]
    };
}
pub mod range { pub const OPEN: u8 = 0; pub const CLOSED: u8 = 1; pub const OTHER: u8 = 2; }
/// What it means for a Print: where the text goes.
pub mod print { pub const STDOUT: u8 = 0; pub const STDERR: u8 = 1; pub const STRING: u8 = 2; pub const PANIC: u8 = 3;
    /// What `write!` gives `write_fmt`, a value that leads to the arguments.
    pub const ARGS: u8 = 4;
}
/// What it means for a Make.
pub mod make { pub const NEW: u8 = 0; pub const CAPACITY: u8 = 1; pub const TEXT: u8 = 2; pub const ARRAY: u8 = 3; }
/// For a Loop that is made of a `for`.
pub const FOR: u8 = 1;
/// For a Loop that is a block with a label.
pub const BLOCK: u8 = 2;
/// For Array and Repeat.
pub const VEC: u8 = 1;
/// `op` of a Bool that is true only in a build that checks for overflow: `cfg!(debug_assertions)`, and what the
/// `debug_assert` macros ask.
pub const IS_DEBUG: u8 = 1;
pub const IF_DEBUG: u8 = 2;
/// For Struct: the other fields come from the value that follows those given.
pub const REST: u8 = 1;
/// What an expression takes a part of, or follows a reference from.
pub fn whole_of(p: &Parser, mut id: u32) -> u32 {
    while let K::Field | K::Index | K::Part | K::Deref = p.nodes[id as usize].kind { id = p.nodes[id as usize].a }
    id
}
/// Flags of the variables of a For, beyond those of the node: the first is `_`, or
/// `mut`; the second has a `&` before it.
pub const FIRST_WILD: u32 = 1;
pub const FIRST_MUT: u32 = 2;
pub const BY_COPY: u32 = 4;

/// Marks a string piece of a `Print`.
pub const PIECE: u32 = 1 << 31;
/// Where the format of a Print piece begins.
pub const SPEC: u32 = 20;
/// How a value is written: what follows the `:` in braces.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Spec {
    pub debug: bool,
    pub plus: bool,
    pub alternate: bool,
    pub zero: bool,
    /// b'x', b'X', b'o', b'b', b'e', b'E', or 0.
    pub radix: u8,
    /// b'<', b'^', b'>', or 0 for what suits the type.
    pub align: u8,
    pub fill: Option<char>,
    pub width: u32,
    pub digits: Option<u32>,
    /// The argument that has the width, and the one with the number of digits, counted from 1.
    pub wide: u32,
    pub exact: u32,
}
impl Spec {
    pub fn is_plain(&self) -> bool { *self == Spec::default() }
    /// `{:?}`
    pub fn is_debug(&self) -> bool { *self == Spec { debug: true, ..Spec::default() } }
}
/// Which argument something in a text to print is for.
#[derive(Clone, Copy, PartialEq)]
enum Of { Next, At(u32), Name(u32, u32), Nothing }
/// A `{}`: what is written there, how, and what has the width and the number of digits.
#[derive(Clone, Copy)]
struct Hole { of: Of, spec: Spec, wide: Of, exact: Of }
pub const NO_TY: u8 = 0xFF;
pub const ERR_TY: u8 = 0xFE;
/// The written type is in `Parser::types`.
pub const BIG_TY: u8 = 0xFD;
/// For a Call.
pub const TYPED: u8 = 0xFC;
pub const CMP: u8 = 10;

// Node flags
/// Contains something that starts or ends a basic block.
pub const CF: u8 = 1;
/// Contains something that may change a variable.
pub const ASG: u8 = 2;
/// Statement followed by `;`.
pub const SEMI: u8 = 4;
pub const PAREN: u8 = 8;
/// A literal that is the direct operand of a unary minus.
pub const NEGLIT: u8 = 16;
pub const MUT: u8 = 32;
/// `let _ = ..`
pub const WILD: u8 = 64;
/// Contains `break`, `continue` or `return`.
pub const JUMP: u8 = 128;
/// Flags that a node has if a part of it has them.
const UP: u8 = CF | ASG | JUMP;

reused!(Node);
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub start: u32,
    pub end: u32,
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub kind: K,
    pub op: u8,
    pub flags: u8,
    /// Height of the subtree as the later passes recurse on it.
    pub depth: u8,
}

/// Deepest syntax tree accepted, and deepest nesting while parsing.
const MAX_DEPTH: u8 = 200;
const MAX_NEST: u32 = 120;
/// How much deeper each macro in another one may lead, and how many of them count for that. rustc's own limit is on them.
const MORE: u32 = 5;
const MACROS: u32 = 128;

// ------------------------------------------------ Bodies

pub struct Parser<'a> {
    pub lx: Lexer<'a>,
    pub nodes: List<Node>,
    pub extra: List<u32>,
    pub strs: Vec<String>,
    pub trees: Vec<Arc<Tree>>,
    /// 128-bit integer literals and constants (`Node::c - 1` when `c != 0`).
    pub big: Vec<u128>,
    /// Written types that are not primitive, and where they stand.
    pub types: Vec<(Type, (u32, u32))>,
    /// The lifetimes that the last `::<..>` gave, and where the first of them stands.
    lives: Vec<crate::written::Lt>, lives_at: (u32, u32),
    /// Where a type stands in `types` that has only lifetimes in its `::<..>`: Rust finds out the types, also those with a default.
    pub bare: Vec<u32>,
    pub pats: Vec<Pat>,
    /// Formats in Print pieces. The first is that of `{}`.
    pub specs: Vec<Spec>,
    holes: Vec<Hole>,
    /// The type whose `impl` block this stands in.
    pub scope: crate::written::Scope<'a>,
    pub diags: Vec<Diag>,
    /// What `use` brings into the blocks of the function.
    pub uses: Vec<Used>,
    /// The blocks of the function that the table of modules knows, by where they begin.
    pub blocks: Vec<(u32, u16)>,
    /// Those that were read, with where each begins and ends.
    pub homes: Vec<(u32, u32, u16)>,
    /// A syntax error ended parsing early.
    pub fatal: bool,
    /// Is there an operation that can fail with known values? `certain` looks for no others.
    pub risky: bool,
    /// What may stay where the lexer is, as in `Item::allows`, and by nodes for what is over, the inner ones first. What it is for the next statement,
    /// if attributes before that say so.
    pub allows: u16, allowed: Vec<(u32, u32, u16)>, allow_next: Option<u16>,
    /// The names of variables that got a tuple, array or struct written on the spot, whose parts `certain` may know, and
    /// how many nodes have been looked at for that. Only where a part is read does anybody look.
    made_of_parts: (Vec<u32>, usize),
    tmp: List<u32>,
    nest: u32,
    /// Directly inside a condition, where `{` starts the body.
    in_cond: bool,
    /// Where the `]` or `}` stands that ends the macro of the library which is read, and for what it is taken.
    closer: (u32, T),
    /// Attributes whose place is still read. Only while this walks over a file for its `#[cfg(..)]`.
    given: Option<Box<Vec<strip::Given<'a>>>>,
    /// In the body of a function, whose items `scan` has found.
    in_function: bool,
    /// How many `let` conditions there are that are not known to stand in the right place.
    lets: u32,
    /// The loops and blocks with a label around this, the innermost last: the start and end of the label,
    /// or NONE, and whether it is a block.
    around: Vec<(u32, u32, bool)>,
    /// What only text from macros needs.
    made: group::Made,
}

/// Syntax shared by copies of the same library function. The checker
/// writes to the nodes and patterns, so every use needs fresh arrays.
pub(crate) struct Body {
    root: u32, nodes: Vec<Node>, extra: Vec<u32>, pats: Vec<Pat>, lines: Vec<u32>,
    types: Vec<(Type, (u32, u32))>, risky: bool,
}
impl Body {
    pub(crate) fn save(p: &Parser, root: u32) -> Option<Box<Self>> {
        if !p.diags.is_empty() || p.fatal || !p.strs.is_empty() || !p.trees.is_empty() || !p.big.is_empty()
            || !p.specs.is_empty() || !p.uses.is_empty() || !p.homes.is_empty() || !p.allowed.is_empty()
            || !p.blocks.is_empty() || !p.holes.is_empty() || !p.bare.is_empty() { return None }
        Some(Box::new(Self {
            root, nodes: p.nodes.to_vec(), extra: p.extra.to_vec(), pats: p.pats.clone(),
            lines: p.lx.lines.to_vec(), types: p.types.clone(), risky: p.risky,
        }))
    }
    pub(crate) fn load(&self, p: &mut Parser) -> u32 {
        p.nodes.extend_from_slice(&self.nodes);
        p.extra.extend_from_slice(&self.extra);
        p.pats.clone_from(&self.pats);
        p.types.clone_from(&self.types);
        p.risky = self.risky;
        p.lx.lines.clear();
        p.lx.lines.extend_from_slice(&self.lines);
        p.lx.nl = self.lines.len() as u32;
        p.lx.pos = p.lx.src.len();
        p.lx.next();
        self.root
    }
}

/// Something from a `use` in a block, and where that begins and ends. `spaces`: whether it is known as a type and as a
/// value, which is only sure for the library.
pub struct Used { pub from: u32, pub to: u32, pub is: Import, pub spaces: [bool; 2] }

/// Flags and height gathered from a node's children.
#[derive(Clone, Copy)]
struct Up { flags: u8, depth: u8 }

enum Macro { Print(u8, bool), Panic(&'static str, &'static str), Assert, AssertCmp(u8), Vec, Matches, Cfg }

impl<'a> Parser<'a> {
    /// Where the `[` of an index stands: rustc reports it there when it is a call of `Index`.
    pub fn bracket(&self, n: Node) -> u32 {
        let text = self.raw(self.nodes[n.a as usize].end, n.end);
        let mut p = 0;
        while p < text.len() && text[p] != b'[' {
            let close: &[u8] = match &text[p..] { [b'/', b'/', ..] => b"\n", [b'/', b'*', ..] => b"*/", _ => { p += 1; continue } };
            p += text[p..].windows(close.len()).position(|w| w == close).unwrap_or(0) + close.len();
        }
        n.end - (text.len() - p) as u32
    }


    pub fn new(src: &'a str, owner: Option<&'a str>) -> Self {
        let n = src.len();
        Parser {
            lx: Lexer::new(src, true),
            nodes: List::with_room(n / 4 + 8),
            extra: List::with_room(n / 8 + 8),
            strs: Vec::new(), trees: Vec::new(), big: Vec::new(), types: Vec::new(), pats: Vec::new(), specs: Vec::new(), holes: Vec::new(), scope: crate::written::Scope { owner, ..Default::default() },
            diags: Vec::new(), uses: Vec::new(), blocks: Vec::new(), homes: Vec::new(),
            fatal: false,
            lives: Vec::new(), lives_at: (0, 0), bare: Vec::new(),
            risky: false,
            made_of_parts: (vec![], 0),
            allows: 0,
            allowed: vec![],
            allow_next: None,
            tmp: List::with_room(16),
            nest: 0,
            in_cond: false,
            closer: (NONE, T::Eof),
            given: None,
            in_function: false,
            lets: 0,
            around: vec![],
            made: group::Made::default(),
        }
    }

    /// The text of one token.
    pub fn src(&self, start: u32, end: u32) -> &'a [u8] {
        let s = &self.lx.src[start as usize..end as usize];
        debug_assert!(!marks::between(s), "marks in {:?}", String::from_utf8_lossy(s));
        s
    }
    /// All bytes there, marks too: for what is inside of a text, to look for one of them, or to compare what may be more than a name.
    #[inline]
    pub fn raw(&self, start: u32, end: u32) -> &'a [u8] { &self.lx.src[start as usize..end as usize] }
    /// The text of any number of them.
    pub fn piece(&self, start: u32, end: u32) -> std::borrow::Cow<'a, [u8]> { marks::plain(&self.lx.src[start as usize..end as usize]) }

    /// Report a syntax error and give up on this function.
    #[cold]
    fn stop(&mut self, d: Diag) -> u32 {
        if !self.fatal {
            self.fatal = true;
            self.diags.push(d);
        }
        self.lx.stop();
        self.err(self.lx.prev_end, self.lx.prev_end)
    }
    #[cold]
    fn unexpected(&mut self, wanted: &str) -> u32 { let d = unexpected(&self.lx, wanted); self.stop(d) }
    #[cold]
    fn stop_unsupported(&mut self, msg: &str) -> u32 {
        let d = diag("unsupported", self.lx.start, self.lx.end, msg.into());
        self.stop(d)
    }
    /// Report an error that parsing can continue after.
    #[cold]
    fn soft(&mut self, code: &'static str, start: u32, end: u32, msg: String, fix: Option<Fix>) {
        if !self.fatal { self.diags.push(diag_fix(code, start, end, msg, fix)) }
    }
    fn expect(&mut self, t: T, name: &str) {
        if self.lx.tok == t { self.lx.next() } else { self.unexpected(name); }
    }

    fn mk(&mut self, kind: K, op: u8, start: u32, end: u32, abc: [u32; 3], up: Up) -> u32 {
        let id = self.nodes.len() as u32;
        if up.depth > MAX_DEPTH && !self.goes_deeper(start, up.depth) { return self.too_deep(start) }
        let [a, b, c] = abc;
        self.nodes.push(Node { start, end, a, b, c, kind, op, flags: up.flags, depth: up.depth });
        id
    }
    fn err(&mut self, start: u32, end: u32) -> u32 {
        self.nodes.push(Node { start, end, a: 0, b: 0, c: 0, kind: K::Err, op: 0, flags: 0, depth: 0 });
        self.nodes.len() as u32 - 1
    }
    #[cold]
    fn too_deep(&mut self, start: u32) -> u32 {
        let d = diag("too-deep", start, start + 1, "this code is nested too deeply; split it into smaller functions".into());
        self.stop(d)
    }

    /// Combine children: flags that propagate, and one more level of depth.
    fn up(&self, flags: u8, kids: &[u32]) -> Up {
        let mut u = Up { flags, depth: 0 };
        for &k in kids { self.join(&mut u, k) }
        u
    }
    #[inline]
    fn join(&self, u: &mut Up, k: u32) {
        let n = &self.nodes[k as usize];
        u.flags |= n.flags & UP;
        u.depth = u.depth.max(n.depth.saturating_add(1));
    }

    // -------------------------------------------- Statements

    /// A `{ .. }` block. `body`: this is a function body.
    pub fn block(&mut self, body: bool) -> u32 {
        let start = self.lx.start;
        if self.lx.tok != T::LBrace { return self.no_brace(body) }
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { return self.too_deep(start) }
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        self.in_function |= body;
        if self.lx.tok == T::Hash || body && self.lx.tok == T::InnerDoc { self.begins_block(body, start) }
        let base = self.tmp.len();
        let (types, known) = (self.types.len(), self.scope.known.len());
        let mut tail = NONE;
        let mut up = Up { flags: 0, depth: 0 };
        let (mut items, mut hidden) = (false, None);
        // One that has items or a `use` in it is like a module.
        let own = if self.blocks.is_empty() { None } else { self.blocks.iter().find(|b| b.0 == start).map(|b| b.1) };
        let outer = own.map(|own| {
            self.homes.push((start, 0, own));
            let inside = self.scope.mods.map(|(m, _)| (m, own));
            std::mem::replace(&mut self.scope.mods, inside)
        });
        let mut allowing = None;
        'each: loop {
            if allowing.is_some() { self.allow_no_more(&mut allowing) }
            if self.made.checking && (matches!(self.lx.tok, T::OuterDoc | T::Hash | T::Fn | T::Struct | T::Const | T::Impl | T::Pub | T::ItemKw | T::OtherKw) || self.begins_rules()) && self.item_in_block() { continue 'each }
            let (id, is_tail) = 'one: {
                if self.lx.tok == T::Hash {
                    if self.strips() { if let Some(s) = self.given_statement() { break 'one s } continue 'each }
                    if self.skip_allow() { continue 'each }
                }
                if self.in_function && matches!(self.lx.tok, T::OuterDoc | T::Hash | T::Fn | T::Struct | T::Const | T::Impl | T::Pub | T::ItemKw) && self.skip_item() { items = true; continue 'each }
                match self.lx.tok {
                    T::RBrace => break 'each,
                    T::Semi => { self.lx.next(); continue 'each }
                    T::Close | T::Defined => { self.between_statements(); continue 'each }
                    T::Open => if self.opens_statements() { continue 'each },
                    T::ItemKw if text(&self.lx) == b"use" => {
                        if !self.begins_statement() || self.scope.mods.is_some() && own.is_none() { hidden = Some((self.lx.start, self.lx.end)) }
                        if !self.use_here(start, types) { break 'each }
                        continue 'each;
                    }
                    T::Eof => {
                        let d = diag("unclosed-brace", start, start + 1, "this `{` is never closed".into());
                        self.stop(d);
                        break 'each;
                    }
                    _ => {}
                }
                if let Some(next) = self.allow_next.take() { allowing = Some((self.nodes.len() as u32, std::mem::replace(&mut self.allows, next))) }
                self.stmt()
            };
            self.join(&mut up, id);
            if is_tail && (self.lx.tok != T::Close || self.is_last(id)) { tail = id; break 'each }
            self.tmp.push(id);
        }
        self.allow_no_more(&mut allowing);
        if let Some((s, e)) = hidden.filter(|_| items || self.scope.mods.is_some()) { self.diags.push(diag("unsupported", s, e, "a `use` can only stand here in the body of a function, and with no comment before it in its line".into())) }
        self.scope.known.truncate(known);
        self.nest -= 1;
        self.in_cond = cond;
        let end = self.lx.end;
        for u in &mut self.uses { if u.from == start { u.to = end } }
        if let Some(home) = outer {
            self.scope.mods = home;
            for h in &mut self.homes { if h.0 == start { h.1 = end } }
        }
        self.lx.next();
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        self.mk(K::Block, 0, start, end, [a, n, tail], up)
    }

    /// Has `scan` seen the item that begins with the current token? It comes first in its line, or after another statement.
    fn begins_statement(&self) -> bool {
        let (before, rest) = self.lx.src.split_at(self.lx.start as usize);
        crate::scan::begins_item(rest) && before.iter().rposition(|&c| c > b' ' || c == b'\n').is_some_and(|i| matches!(before[i], b'\n' | b'{' | b'}' | b';'))
    }
    /// Skip attributes like `#[allow(..)]` before a statement. They are about warnings, of which there are none, but some are errors.
    fn skip_allow(&mut self) -> bool {
        let (before, count) = (self.lx.clone(), self.diags.len());
        let mut attrs = crate::item::Attrs { allows: self.allows, ..Default::default() };
        let mut fine = true;
        // Some may not stand before all of what follows.
        let not_here = |lx: &Lexer| [&b"rustfmt"[..], b"clippy", b"deprecated"].iter().any(|n| lx.ahead().strip_prefix(b"[").is_some_and(|r| r.trim_ascii_start().starts_with(n)));
        while fine && self.lx.tok == T::Hash { fine = !not_here(&self.lx) && crate::item::attribute(&mut self.lx, &mut self.diags, &mut attrs) && attrs.harmless() }
        // rustc looks at them twice here, so what is forbidden may not even be allowed before that.
        fine &= attrs.allows >> crate::certain::FORBIDS & attrs.allowing == 0;
        if fine && matches!(self.lx.tok, T::Let | T::LBrace | T::If | T::Match | T::For | T::While | T::Loop) { self.allow_next = Some(attrs.allows); return true }
        self.diags.truncate(count);
        self.lx = before;
        false
    }
    /// What is said of a block inside of its braces. Only that of a function matters to what comes after `strip`.
    #[cold]
    fn begins_block(&mut self, body: bool, start: u32) {
        if self.strips() { self.inner_attributes(if self.made.body == start { Place::InFn } else { Place::InBlock }) }
        else if body { self.begins_body() }
    }
    /// What is said of a whole function inside of its braces.
    fn begins_body(&mut self) {
        let mut attrs = crate::item::Attrs { allows: self.allows, ..Default::default() };
        while self.lx.tok == T::InnerDoc || self.lx.tok == T::Hash && crate::item::inner_attribute(&mut self.lx, &mut attrs) { if self.lx.tok == T::InnerDoc { self.lx.next() } }
        self.allows = attrs.allows;
    }
    /// The statement that began with this many nodes is over, and with it what its attributes allowed.
    #[cold]
    fn allow_no_more(&mut self, from: &mut Option<(u32, u16)>) {
        let Some((from, before)) = from.take() else { return };
        self.allowed.push((from, self.nodes.len() as u32, std::mem::replace(&mut self.allows, before)));
    }
    /// What may stay at this node: see `Item::allows`.
    pub fn allowed_at(&self, id: u32) -> u16 { self.allowed.iter().find(|a| (a.0..a.1).contains(&id)).map_or(self.allows, |a| a.2) }
    /// Is this allowed everywhere in it?
    pub fn allows_always(&self, what: u16) -> bool { self.allows & what == what && self.allowed.iter().all(|a| a.2 & what == what) }
    /// Skip an item if `scan` made one of its own from it.
    fn skip_item(&mut self) -> bool {
        let before = self.lx.clone();
        while self.lx.tok == T::OuterDoc { self.lx.next() }
        if !self.begins_statement() || crate::scan::inner_item(&self.lx) != Some(false) { self.lx = before; return false }
        while matches!(self.lx.tok, T::Hash | T::OuterDoc) {
            if self.lx.tok == T::Hash { self.lx.next(); crate::item::skip_group(&mut self.lx) } else { self.lx.next() }
        }
        if self.lx.tok == T::Pub { self.lx.next(); if self.lx.tok == T::LParen { crate::item::skip_group(&mut self.lx) } }
        // A `const fn` ends with its body.
        let to_semi = matches!(text(&self.lx), b"type" | b"static") || self.lx.tok == T::Const && { self.lx.next(); self.lx.tok != T::Fn };
        loop {
            match self.lx.tok {
                T::Semi => { self.lx.next(); return true }
                T::Eof | T::Bad => return true,
                T::LBrace if !to_semi => { crate::item::skip_group(&mut self.lx); return true }
                T::LParen | T::LBracket | T::LBrace => crate::item::skip_group(&mut self.lx),
                _ => self.lx.next(),
            }
        }
    }

    /// `use ..;` in the block that begins at `start` and has the types from `types` on. False if there is no going on.
    #[inline(never)]
    fn use_here(&mut self, start: u32, types: usize) -> bool {
        self.lx.next();
        let list = crate::names::import(&mut self.lx, &mut self.diags);
        let Some(mut list) = list else { self.fatal = true; self.lx.stop(); return false };
        // The table of modules knows what it brings.
        if self.scope.mods.is_some() { return true }
        crate::names::at_root(&mut list, &mut self.diags);
        for mut i in list {
            // The path may begin with what another `use` brings in.
            let (first, rest) = i.path.split_at(i.path.find("::").unwrap_or(i.path.len()));
            if let Some(k) = self.scope.known.iter().rev().find(|k| *k.0 == *first) { i.path = format!("{}{rest}", k.1).into() }
            if i.name.is_empty() { self.uses.push(Used { from: start, to: 0, is: i, spaces: [true; 2] }); continue }
            if !i.path.contains("::") && i.path != i.name { self.diags.push(diag("unsupported", i.at.0, i.at.1, format!("`{}` cannot have another name inside a function; put this `use` at the beginning of the file", i.path))) }
            let src = self.lx.src;
            let star = |at: (u32, u32)| src[at.0 as usize] == b'*';
            if self.uses.iter().any(|u| u.from == start && u.is.name == i.name && !star(u.is.at)) && !star(i.at) && !i.name.starts_with("_ ") {
                self.diags.push(diag("duplicate-name", i.at.0, i.at.1, format!("`{}` is defined more than once", i.name)));
            }
            // A function is no name of a type.
            let spaces = if crate::names::in_library(&i.path) { crate::names::spaces(&i.path) } else { [true; 2] };
            if spaces[Space::Type as usize] {
                let mut before = String::new();
                for t in &self.types[types..] { before.push(' '); t.0.write(&mut before) }
                if before.split(|c: char| c != '_' && !c.is_alphanumeric()).any(|w| *w == *i.name) {
                    // What follows would only say that this type is another one.
                    self.stop(diag("unsupported", i.at.0, i.at.1, format!("this block uses the type `{}` before this; put the `use` first", i.name)));
                    return false;
                }
                // What a `*` brings gives way to what is written out, and two of them to nothing.
                let same = || self.uses.iter().filter(|u| u.from == start && u.is.name == i.name);
                if !star(i.at) || same().next().is_none() { self.scope.known.push((i.name.clone(), i.path.clone())) }
                else if same().all(|u| star(u.is.at)) && same().any(|u| u.is.path != i.path) { self.scope.known.push((i.name.clone(), format!("?vague{}{}", crate::modules::SEP, i.name).into())) }
            }
            self.uses.push(Used { from: start, to: 0, is: i, spaces });
        }
        true
    }

    /// One statement, and whether it is the block's final value.
    #[inline(always)]
    fn stmt(&mut self) -> (u32, bool) {
        if self.lx.tok != T::OuterDoc { return self.plain_stmt() }
        let (s, e) = (self.lx.start, self.lx.end);
        while self.lx.tok == T::OuterDoc { self.lx.next() }
        let discards = self.lx.tok == T::Underscore;
        let (id, tail) = match self.lx.tok {
            T::RBrace | T::Semi => (self.err(s, e), false),
            _ => self.plain_stmt(),
        };
        // rustc applies the comment to the first operand of an expression,
        // where it is an error, so allow only what is a unit.
        let n = &self.nodes[id as usize];
        let unit = matches!(
            n.kind,
            K::Let | K::Bind | K::Path | K::Call | K::If | K::Match | K::While | K::For | K::Loop | K::Block | K::Print | K::Assert | K::AssertCmp | K::Panic
        );
        if !unit || discards || n.flags & PAREN != 0 {
            let msg = "a doc comment is not allowed here; use a plain comment".into();
            let fix = self.src(s, e).starts_with(b"//").then(|| Fix {
                description: "use a plain comment".into(), start: s, end: s + 3, replacement: "//".into(),
            });
            self.soft("doc-comment", s, e, msg, fix);
        }
        (id, tail)
    }

    fn plain_stmt(&mut self) -> (u32, bool) {
        match self.lx.tok {
            T::Let => return (self.let_stmt(), false),
            T::Fn => return (self.stop_unsupported("a function inside another must stand in its braces, and without a comment before it in its line"), false),
            T::ItemKw | T::Struct | T::Impl | T::Const | T::Pub => return (self.stop_unsupported("an item inside a function must stand in its braces, and without a comment before it in its line"), false),
            _ => {}
        }
        // A block-like expression that starts a statement ends it, unless `.` follows.
        if matches!(self.lx.tok, T::LBrace | T::If | T::While | T::For | T::Loop | T::Match | T::Lifetime | T::Open | T::Ident | T::OtherKw) && (!matches!(self.lx.tok, T::Ident | T::OtherKw) || self.is_braced()) {
            let mut e = self.primary();
            if !matches!(self.lx.tok, T::Dot | T::Question) && self.has_ended(e) {
                match self.lx.tok {
                    T::RBrace | T::Close => return (e, true),
                    T::Semi => { self.lx.next(); self.nodes[e as usize].flags |= SEMI }
                    _ => {}
                }
                if matches!(
                    self.lx.tok,
                    T::Plus | T::Slash | T::Percent | T::EqEq | T::Ne | T::Lt | T::Le | T::Gt | T::Ge | T::As
                        | T::Shl | T::Shr | T::Caret
                ) {
                    return (self.block_as_operand(e), false);
                }
                return (e, false);
            }
            e = self.postfix(e);
            e = self.climb(e, 0);
            return self.end_stmt(e);
        }
        let e = self.expr(0);
        self.end_stmt(e)
    }

    /// Is this name or word that of a macro with its arguments in `{ .. }`, or `unsafe` before a block?
    #[inline]
    fn is_braced(&self) -> bool {
        let ahead = |n: usize| self.lx.src.get(self.lx.pos + n);
        (self.lx.tok == T::OtherKw || ahead(0) == Some(&b'!') && ahead(1) != Some(&b'(')) && self.is_block_after_all()
    }
    #[cold]
    fn is_block_after_all(&self) -> bool {
        if self.lx.tok == T::OtherKw { return self.is_unsafe_block() }
        self.lx.src[self.lx.pos + 1..].trim_ascii_start().first() == Some(&b'{')
    }

    /// `{ .. } + 1` at the start of a statement.
    #[cold]
    fn block_as_operand(&mut self, e: u32) -> u32 {
        let n = self.nodes[e as usize];
        let s = String::from_utf8_lossy(&self.piece(n.start, n.end)).into_owned();
        let fix = Fix { description: "add parentheses".into(), start: n.start, end: n.end, replacement: format!("({s})") };
        let msg = "the statement ended at the `}` before this; to use that value, put it in parentheses".into();
        let d = diag_fix("syntax", self.lx.start, self.lx.end, msg, Some(fix));
        self.stop(d)
    }

    /// The value of a statement or of an arm is read. In it, a block behind a `..` ends what stands there, and one behind
    /// a sign is neither called nor indexed: rustc refuses `.. { x } * 2;` and `-{ a }[0];`, which are fine elsewhere.
    #[inline]
    fn whole_value(&mut self, e: u32) {
        let n = &self.nodes[e as usize];
        if n.kind == K::Range || matches!(self.lx.src.get(n.start as usize), Some(b'-' | b'!' | b'&' | b'*')) { self.no_block_operand(e, false) }
    }
    #[cold]
    fn no_block_operand(&mut self, mut e: u32, behind_range: bool) {
        loop {
            let n = self.nodes[e as usize];
            // What is in a fragment or call was no part of this statement.
            if n.flags & PAREN != 0 || self.whole(e).is_some() { return }
            let ends = match n.kind {
                K::Range => {
                    if n.b != NONE { self.no_block_operand(n.b, true) }
                    if n.a == NONE { return }
                    false
                }
                K::Bin | K::And | K::Or | K::Cast => behind_range,
                K::Index | K::Part | K::Invoke => true,
                K::Neg | K::Not | K::Deref | K::Ref | K::Field | K::Method | K::Try | K::Assign | K::AssignOp => false,
                _ => return,
            };
            e = n.a;
            let b = self.nodes[e as usize];
            if !ends || b.flags & PAREN != 0 || self.whole(e) == Some(true) || !matches!(b.kind, K::Block | K::If | K::While | K::For | K::Loop | K::Match) { continue }
            let s = self.raw(b.start, b.end);
            // What a macro of the library is made of does not look like one.
            let word = s.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
            if !matches!(&s[..word], b"" | b"if" | b"while" | b"for" | b"loop" | b"match") { return }
            let fix = Fix { description: "add parentheses".into(), start: b.start, end: b.end, replacement: format!("({})", String::from_utf8_lossy(s)) };
            return self.soft("syntax", b.start, b.end, "in a statement, nothing but `.` or `?` can follow the `}` of this; put it in parentheses".into(), Some(fix));
        }
    }

    fn end_stmt(&mut self, e: u32) -> (u32, bool) {
        self.whole_value(e);
        if matches!(self.lx.tok, T::RBrace | T::Close) { return (e, true) }
        self.nodes[e as usize].flags |= SEMI;
        self.semi();
        (e, false)
    }

    /// The `;` after a statement; a missing one is reported and assumed when
    /// what follows clearly begins something new.
    fn semi(&mut self) {
        if self.lx.tok == T::Semi { return self.lx.next() }
        if self.fatal || self.fragment_ends() { return }
        let at = self.lx.prev_end;
        let new_line = self.lx.lines.last().is_some_and(|&l| l > at);
        let starts = matches!(
            self.lx.tok,
            T::Let | T::If | T::While | T::For | T::Loop | T::Match | T::Return | T::Break | T::Continue | T::RBrace | T::Lifetime
        ) || new_line && matches!(self.lx.tok, T::Ident | T::Up | T::SelfValue | T::SelfType | T::Int | T::True | T::False);
        if starts {
            self.soft("missing-semicolon", at, at, "expected `;` here".into(), Some(insert(at, ";", "add `;`")));
        } else {
            self.unexpected("`;` or an operator");
        }
    }

    fn let_stmt(&mut self) -> u32 {
        let start = self.lx.start;
        self.lx.next();
        // A name that a type or value follows is the common case.
        let mut flags = 0;
        let next = self.lx.ahead();
        let plain = self.lx.tok == T::Ident && matches!(next.first(), Some(b':' | b'=' | b';')) && !next.starts_with(b"::") && text(&self.lx) != b"None";
        // `mut name @ pattern`
        let bound = self.lx.tok == T::Mut && {
            let rest = next.iter().position(|&c| !lex::is_ident(c)).map_or(&[][..], |i| &next[i..]);
            rest.iter().find(|c| !c.is_ascii_whitespace() && !crate::marks::is_mark(**c)) == Some(&b'@')
        };
        if !plain && (self.lx.tok != T::Mut || bound) { return self.let_pattern(start) }
        if self.lx.tok == T::Mut {
            flags |= MUT;
            self.lx.next();
            if self.lx.tok != T::Ident { return self.unexpected("a variable name") }
        }
        check_binding(&self.lx, &mut self.diags);
        let name = self.extra.len();
        self.extra.extend([self.lx.start, self.lx.end, self.lx.hash, 0]);
        self.lx.next();
        let mut ann = NO_TY;
        if self.lx.tok == T::Colon {
            self.lx.next();
            ann = self.ty(true);
            if ann == BIG_TY { self.extra[name + 3] = self.types.len() as u32 - 1 }
        }
        let mut init = NONE;
        let mut up = Up { flags, depth: 0 };
        if self.lx.tok == T::Eq {
            self.lx.next();
            init = self.expr(0);
            self.join(&mut up, init);
            if self.lx.tok == T::Else { return self.needless_else(start, (name, ann, init), up) }
        }
        let end = self.lx.prev_end;
        self.semi();
        self.mk(K::Let, ann, start, end, [name as u32, init, NONE], up)
    }

    /// A written type as `op`.
    fn ty(&mut self, generic: bool) -> u8 {
        let start = self.lx.start;
        match self.whole_ty(generic) {
            Some(Type::Prim(t)) => t as u8,
            Some(t) => { self.types.push((t, (start, self.lx.prev_end))); BIG_TY }
            None => ERR_TY,
        }
    }
    fn whole_ty(&mut self, generic: bool) -> Option<Type> {
        if self.made.checking { self.a_type(false); return (!self.fatal).then_some(Type::Open) }
        let n = self.diags.len();
        self.lx.open = generic;
        let t = crate::written::ty(&mut self.lx, &mut self.diags, generic, &mut self.scope, 0);
        if t.is_none() && (self.lx.tok == T::Bad || self.diags[n..].iter().any(|d| d.code == "syntax")) {
            self.fatal = true;
            self.lx.stop();
        }
        t
    }

    // -------------------------------------------- Expressions

    /// A whole text that is one expression.
    pub fn only_expr(&mut self) -> u32 {
        self.lx.next();
        let e = self.expr(0);
        if self.lx.tok != T::Eof { self.unexpected("an operator or the end"); }
        self.only_conditions(e, false);
        e
    }

    /// The value of a constant from its `=`, to just after its `;`, as a block.
    pub fn value(&mut self) -> u32 {
        self.lx.next();
        let (start, e) = (self.lx.start, self.expr(0));
        let end = self.lx.prev_end;
        if self.lx.tok != T::Semi { self.unexpected("an operator or `;`"); } else { self.lx.next() }
        let up = self.up(0, &[e]);
        self.mk(K::Block, 0, start, end, [0, 0, e], up)
    }

    /// An expression made of operators binding at least as tightly as `min`.
    fn expr(&mut self, min: u8) -> u32 {
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { return self.too_deep(self.lx.start) }
        let e = if self.lx.tok == T::Underscore && min <= 1 {
            self.discard()
        } else {
            let lhs = self.prefix();
            self.climb(lhs, min)
        };
        self.nest -= 1;
        e
    }

    /// Wildcard assignment evaluates to unit. Its right hand side has its
    /// own temporary scope and, unlike a let binding, extends no lifetimes.
    #[cold]
    fn discard(&mut self) -> u32 {
        let start = self.lx.start;
        let mut next = self.lx.clone();
        next.next();
        if next.tok != T::Eq { return self.primary() }
        self.lx.next();
        self.lx.next();
        let init = self.expr(1);
        let end = self.nodes[init as usize].end;
        let a = self.extra.len() as u32;
        self.extra.extend([start, start + 1, 0, 0]);
        let stmt = self.mk(K::Let, NO_TY, start, end, [a, init, NONE], self.up(WILD | SEMI, &[init]));
        self.extra.push(stmt);
        self.mk(K::Block, 0, start, end, [a + 4, 1, NONE], self.up(0, &[stmt]))
    }

    /// Does a path-qualified type after `as` end in `Box`, `Rc`, or `Weak`?
    #[cold]
    #[inline(never)]
    fn leads_qualified_cast(&self) -> bool {
        let (s, mut i, mut last) = (self.lx.src, self.lx.start as usize, &b""[..]);
        loop {
            while i < s.len() && s[i].is_ascii_whitespace() { i += 1 }
            if s.get(i..i + 2) == Some(b"::") { i += 2; continue }
            let start = i;
            while i < s.len() && crate::lex::is_ident(s[i]) { i += 1 }
            if i == start { break }
            last = &s[start..i];
            while i < s.len() && s[i].is_ascii_whitespace() { i += 1 }
            if s.get(i..i + 2) == Some(b"::") { i += 2 } else { break }
        }
        matches!(last, b"Box" | b"Rc" | b"Weak")
    }

    /// Extend `lhs` with binary operators, casts and assignments.
    fn climb(&mut self, mut lhs: u32, min: u8) -> u32 {
        loop {
            let t = self.lx.tok;
            let prec = match t {
                T::As => {
                    // `as` binds tighter than every other operator here.
                    let (start, left, word) = (self.start_of(lhs), self.left(lhs), self.lx.start);
                    self.lx.next();
                    let to = self.lx.start;
                    // After these, `<` is no comparison.
                    let leads = self.lx.tok == T::And
                        || self.lx.tok == T::Ident && (crate::item::prim(self.src(self.lx.start, self.lx.end)).is_none()
                            || self.lx.src.get(self.lx.end as usize..self.lx.end as usize + 2) == Some(b"::") && self.leads_qualified_cast())
                        || self.lx.tok == T::PathSep && self.leads_qualified_cast();
                    let ty = if self.lx.tok == T::Underscore { self.lx.next(); NO_TY } else { self.ty(leads) };
                    let end = self.lx.prev_end;
                    let up = self.up(0, &[lhs]);
                    self.joins(start, end, &[left, word, to]);
                    lhs = self.mk(K::Cast, ty, start, end, [lhs, (self.types.len() as u32).wrapping_sub(1), 0], up);
                    if matches!(self.lx.tok, T::Lt | T::Shl) && !self.fatal && !matches!(self.lx.src[end as usize - 1], b')' | marks::CLOSE) { self.cast_before_less(start, end) }
                    continue;
                }
                T::Star | T::Slash | T::Percent => 11,
                T::Plus | T::Minus => 10,
                T::Shl | T::Shr => 9,
                T::And => 8,
                T::Caret => 7,
                T::Or => 6,
                T::EqEq | T::Ne | T::Lt | T::Le | T::Gt | T::Ge => 5,
                T::AndAnd => 4,
                T::OrOr => 3,
                T::Eq | T::PlusEq | T::MinusEq | T::StarEq | T::SlashEq | T::PercentEq | T::AndEq | T::OrEq
                | T::CaretEq | T::ShlEq | T::ShrEq => 1,
                T::DotDot if min <= 2 => {
                    // Nothing goes on after a range: `1..2..` is none.
                    let l = &self.nodes[lhs as usize];
                    if l.kind == K::Range && l.flags & PAREN == 0 { return lhs }
                    lhs = self.range(lhs);
                    continue;
                }
                T::LArrow if min <= 5 => {
                    let (s, e) = (self.lx.start, self.lx.end);
                    let fix = Fix { description: "add a space".into(), start: s, end: e, replacement: "< -".into() };
                    let d = diag_fix("syntax", s, e, "Rust reads `<-` as one token; write `< -`".into(), Some(fix));
                    return self.stop(d);
                }
                _ => return lhs,
            };
            if prec < min { return lhs }
            let (start, left) = (self.start_of(lhs), self.left(lhs));
            let op_start = self.lx.start;
            if matches!(t, T::Plus | T::Minus) && self.step_operator(lhs, t) {
                lhs = self.err(start, self.lx.prev_end);
                continue;
            }
            self.lx.next();
            if prec == 1 {
                let rhs = self.expr(1);
                let end = self.nodes[rhs as usize].end;
                self.joins(start, end, &[left, op_start, self.right(rhs)]);
                if t == T::Eq && self.is_taken_apart(lhs) { lhs = self.assign_parts(lhs, rhs); continue }
                if !matches!(self.nodes[lhs as usize].kind, K::Path | K::Field | K::Index | K::Part | K::Deref) {
                    if self.nodes[lhs as usize].kind != K::Err {
                        let e = self.nodes[lhs as usize].end;
                        self.soft("invalid-assignment", start, e, "only a variable, a field or an element can be assigned to".into(), None);
                    }
                    lhs = self.err(start, end);
                    continue;
                }
                let up = self.up(ASG, &[lhs, rhs]);
                let (k, op) = if t == T::Eq { (K::Assign, 0) } else { (K::AssignOp, t as u8 - T::PlusEq as u8) };
                if k == K::AssignOp { self.risks(op, lhs, rhs, true) }
                lhs = self.mk(k, op, start, end, [lhs, rhs, 0], up);
                continue;
            }
            let rhs = self.expr(prec + 1);
            let end = self.nodes[rhs as usize].end;
            self.joins(start, end, &[left, op_start, self.right(rhs)]);
            if prec == 5 {
                let l = &self.nodes[lhs as usize];
                if l.kind == K::Bin && l.op >= CMP && l.flags & PAREN == 0 {
                    self.soft("chained-comparison", start, end, "comparisons cannot be chained; use `&&` or parentheses".into(), None);
                    lhs = self.err(start, end);
                    continue;
                }
            }
            lhs = if prec == 4 || prec == 3 {
                let up = self.up(CF, &[lhs, rhs]);
                self.mk(if prec == 4 { K::And } else { K::Or }, 0, start, end, [lhs, rhs, op_start], up)
            } else {
                // Later passes walk down the left side in a loop, so a long
                // chain such as a + b + c + .. does not add depth.
                let mut up = self.up(0, &[lhs, rhs]);
                let l = &self.nodes[lhs as usize];
                if l.kind == K::Bin {
                    up.depth = l.depth.max(self.nodes[rhs as usize].depth.saturating_add(1));
                }
                self.risks(t as u8 - T::Plus as u8, lhs, rhs, false);
                self.mk(K::Bin, t as u8 - T::Plus as u8, start, end, [lhs, rhs, op_start], up)
            };
        }
    }

    /// Could `certain` know the value of this?
    fn may_be_known(&mut self, id: u32) -> bool {
        let n = self.nodes[id as usize];
        match n.kind {
            K::Deref | K::Ref | K::Str => false,
            K::Field | K::Index => self.part_may_be_known(n.a),
            _ => true,
        }
    }
    /// The same for a part of this.
    #[inline(never)]
    fn part_may_be_known(&mut self, of: u32) -> bool {
        let n = self.nodes[of as usize];
        if n.kind != K::Path { return self.has_parts(of) }
        for i in self.made_of_parts.1..self.nodes.len() {
            let n = self.nodes[i];
            match n.kind {
                K::Let if n.b != NONE && self.has_parts(n.b) => self.made_of_parts.0.push(self.extra[n.a as usize + 2]),
                K::Assign if self.nodes[n.a as usize].kind == K::Path && self.has_parts(n.b) => self.made_of_parts.0.push(self.nodes[n.a as usize].c),
                _ => {}
            }
        }
        self.made_of_parts.1 = self.nodes.len();
        self.made_of_parts.0.contains(&n.c)
    }
    /// Is this a tuple, array or struct that is written here?
    fn has_parts(&self, mut id: u32) -> bool {
        loop {
            let n = &self.nodes[id as usize];
            match n.kind {
                K::Block if n.c != NONE => id = n.c,
                K::Tuple | K::Array | K::Struct => return true,
                // Perhaps one with a `struct S(..);`.
                K::Call => return self.lx.src[self.extra[n.b as usize - 3] as usize].is_ascii_uppercase(),
                _ => return false,
            }
        }
    }
    /// Set `risky` if this operator can fail with known values. `assigns`: it changes what stands on its left.
    fn risks(&mut self, op: u8, a: u32, b: u32, assigns: bool) {
        self.risky |= match op {
            // Of what is changed, only a variable may be known, and only if nothing but simple statements stand between that
            // and where it got its value.
            0..=2 if assigns => matches!(self.nodes[a as usize].kind, K::Path | K::Field) && self.may_be_known(a) && self.may_be_known(b) && !(a as usize).checked_sub(1).is_some_and(|i| {
                matches!(self.nodes[i].kind, K::If | K::Bin | K::Method | K::Call | K::While | K::For | K::Loop | K::Match | K::Index | K::Invoke | K::Print)
            }),
            0..=2 => self.may_be_known(a) && self.may_be_known(b),
            // Dividing by a small number that is not zero is always right, and so is shifting by one.
            3 | 4 | 8 | 9 => self.may_be_known(b) && { let r = &self.nodes[b as usize]; !(r.kind == K::Lit && r.b == 0 && r.a.wrapping_sub(1) < 7) },
            _ => false,
        }
    }

    #[cold]
    fn cast_before_less(&mut self, start: u32, end: u32) {
        let s = String::from_utf8_lossy(&self.piece(start, end)).into_owned();
        let fix = Fix { description: "add parentheses".into(), start, end, replacement: format!("({s})") };
        let (s, e) = (self.lx.start, self.lx.end);
        let msg = "`<` after a type in `as` starts generic arguments; put the cast in parentheses".into();
        self.soft("cast-before-less-than", s, e, msg, Some(fix));
    }

    /// Report `x++;` and `x--;`, which Rust does not have.
    fn step_operator(&mut self, lhs: u32, t: T) -> bool {
        let p = self.lx.pos;
        let c = if t == T::Plus { b'+' } else { b'-' };
        let s = self.lx.src;
        if s.get(p) != Some(&c) || s[p + 1..].trim_ascii_start().first() != Some(&b';') { return false }
        let n = self.nodes[lhs as usize];
        let (c, end) = (c as char, p as u32 + 1);
        let fix = (n.kind == K::Path).then(|| Fix {
            description: format!("use `{c}= 1`"), start: n.end, end, replacement: format!(" {c}= 1"),
        });
        self.soft("no-step-operator", self.lx.start, end, format!("Rust has no `{c}{c}` operator"), fix);
        self.lx.next();
        self.lx.next();
        true
    }

    /// Unary operators, `return` and `break`, then a postfix expression.
    // Most operands are simple names or numbers. Keep their path through
    // the precedence parser independent of the larger recursive productions.
    #[inline]
    fn prefix(&mut self) -> u32 {
        let e = match self.lx.tok {
            T::Ident | T::SelfValue => self.name(),
            T::Int => self.integer(),
            _ => return self.other_prefix(),
        };
        self.postfix(e)
    }

    fn other_prefix(&mut self) -> u32 {
        let start = self.lx.start;
        let t = self.lx.tok;
        match t {
            T::Minus | T::Not | T::And | T::AndAnd | T::Star => {
                self.nest += 1;
                if self.nest > MAX_NEST && self.no_room() { return self.too_deep(start) }
                self.lx.next();
                let mutable = matches!(t, T::And | T::AndAnd) && self.lx.tok == T::Mut;
                if matches!(t, T::And | T::AndAnd) && self.lx.tok == T::Ident && text(&self.lx) == b"raw" && [&b"const"[..], b"mut"].iter().any(|w| self.lx.ahead().starts_with(w)) { return self.stop_unsupported("raw pointers are not supported") }
                if mutable { self.lx.next() }
                let e = self.prefix();
                self.nest -= 1;
                let end = self.nodes[e as usize].end;
                self.joins(start, end, &[start, self.right(e)]);
                if t == T::Minus {
                    if self.nodes[e as usize].kind == K::Lit { self.nodes[e as usize].flags |= NEGLIT } else { self.risky |= self.may_be_known(e) }
                }
                let up = self.up(if mutable { ASG } else { 0 }, &[e]);
                let kind = match t { T::Minus => K::Neg, T::Not => K::Not, T::Star => K::Deref, _ => K::Ref };
                if t != T::AndAnd { return self.mk(kind, mutable as u8, start, end, [e, 0, 0], up) }
                let e = self.mk(kind, mutable as u8, start + 1, end, [e, 0, 0], up);
                let up = self.up(0, &[e]);
                self.mk(kind, 0, start, end, [e, 0, 0], up)
            }
            T::Return | T::Break => {
                self.lx.next();
                let (to, label) = if t == T::Break { self.target("break") } else { (0, 0) };
                let value = if self.can_begin_value() && !(t == T::Break && self.in_cond && self.lx.tok == T::LBrace) {
                    let cond = std::mem::replace(&mut self.in_cond, false);
                    let e = self.expr(0);
                    self.in_cond = cond;
                    e
                } else {
                    NONE
                };
                let end = self.lx.prev_end;
                let up = if value == NONE { self.up(CF | JUMP, &[]) } else { self.up(CF | JUMP, &[value]) };
                self.mk(if t == T::Return { K::Return } else { K::Break }, label, start, end, [value, to, 0], up)
            }
            T::Continue => {
                self.lx.next();
                let (to, label) = self.target("continue");
                if self.lx.tok == T::As { return self.unexpected("`;`") }
                self.mk(K::Continue, label, start, self.lx.prev_end, [0, to, 0], Up { flags: CF | JUMP, depth: 0 })
            }
            T::Or | T::OrOr => self.closure(false),
            T::OtherKw if text(&self.lx) == b"move" => self.closure(true),
            T::Let => self.let_condition(),
            T::DotDot => self.range(NONE),
            T::Plus => {
                let (s, e) = (self.lx.start, self.lx.end);
                let fix = Fix { description: "remove `+`".into(), start: s, end: e, replacement: String::new() };
                let d = diag_fix("syntax", s, e, "Rust has no unary `+`".into(), Some(fix));
                self.stop(d)
            }
            _ => { let e = self.primary(); self.postfix(e) }
        }
    }

    /// `a..b` from its `..`, where `from` is NONE if nothing stands before it.
    fn range(&mut self, from: u32) -> u32 {
        let start = if from == NONE { self.lx.start } else { self.start_of(from) };
        let op = match text(&self.lx) { b".." => range::OPEN, b"..=" => range::CLOSED, _ => return self.unexpected("`..` or `..=`") };
        self.lx.next();
        let open = matches!(self.lx.tok, T::RBracket | T::RParen | T::Comma | T::Semi | T::RBrace | T::Close | T::Eof) || self.in_cond && self.lx.tok == T::LBrace;
        if open && op == range::CLOSED { return self.unexpected("the end of the range") }
        let to = if open { NONE } else { self.expr(3) };
        let mut up = Up { flags: 0, depth: 0 };
        for e in [from, to] { if e != NONE { self.join(&mut up, e) } }
        self.mk(K::Range, op, start, self.lx.prev_end, [from, to, 0], up)
    }

    /// Whether the token after `return` or `break` starts its value.
    fn can_begin_value(&self) -> bool {
        matches!(
            self.lx.tok,
            T::Ident | T::SelfValue | T::SelfType | T::Up | T::Const | T::Int | T::Float | T::Str | T::Char | T::Lifetime | T::Bad | T::Break
                | T::Continue | T::Return | T::False | T::True | T::For | T::If | T::Loop | T::Match | T::While
                | T::OtherKw | T::LParen | T::LBrace | T::LBracket | T::DotDot | T::PathSep | T::Not | T::AndAnd
                | T::OrOr | T::Minus | T::Star | T::And | T::Or | T::Lt | T::Shl | T::LArrow | T::Hash | T::Open
        )
    }

    /// Fields, method calls and indexing.
    #[inline]
    fn postfix(&mut self, e: u32) -> u32 {
        match self.lx.tok {
            T::Dot | T::Question | T::LParen | T::LBracket => self.postfixes(e),
            _ => e,
        }
    }

    fn postfixes(&mut self, mut e: u32) -> u32 {
        loop {
            match self.lx.tok {
                T::Dot => {
                    let (start, left) = (self.start_of(e), self.left(e));
                    self.lx.next();
                    let (s, end, hash) = (self.lx.start, self.lx.end, self.lx.hash);
                    match self.lx.tok {
                        T::Ident => {}
                        T::Int | T::Float => { e = self.parts(e, start, left); continue }
                        _ => return self.unexpected("a field or method name"),
                    }
                    self.lx.next();
                    let mut written = [0; 2];
                    if self.lx.tok == T::PathSep {
                        self.lx.next();
                        written = self.angles();
                        if self.no_lives() { return self.err(start, end) }
                        if self.lx.tok != T::LParen { return self.unexpected("`(`") }
                    }
                    if self.lx.tok != T::LParen {
                        let up = self.up(0, &[e]);
                        self.joins_end(start, end, left);
                        e = self.mk(K::Field, 0, start, end, [e, s, end], up);
                        continue;
                    }
                    let base = self.args();
                    // The method may change its receiver.
                    let mut up = self.up(ASG, &[e]);
                    let (args, n) = self.named([written[0], written[1], s, end, hash], base, &mut up);
                    self.joins_end(start, self.lx.prev_end, left);
                    e = self.mk(K::Method, 0, start, self.lx.prev_end, [e, args, n], up);
                }
                T::Question => {
                    let (start, left) = (self.start_of(e), self.left(e));
                    self.lx.next();
                    let up = self.up(CF | JUMP, &[e]);
                    self.joins_end(start, self.lx.prev_end, left);
                    e = self.mk(K::Try, 0, start, self.lx.prev_end, [e, 0, 0], up);
                }
                T::LParen => {
                    let (start, left) = (self.start_of(e), self.left(e));
                    if self.nodes[e as usize].kind == K::Err {
                        // Already reported.
                        let base = self.args();
                        self.tmp.truncate(base);
                        e = self.err(start, self.lx.prev_end);
                        continue;
                    }
                    // `{ .. } (..)` is not a call.
                    let base = self.args();
                    let mut up = self.up(ASG, &[e]);
                    for i in base..self.tmp.len() { self.join(&mut up, self.tmp[i]) }
                    let [a, n] = self.listed(base);
                    self.joins_end(start, self.lx.prev_end, left);
                    e = self.mk(K::Invoke, 0, start, self.lx.prev_end, [e, a, n], up);
                }
                T::LBracket => {
                    let (start, left) = (self.start_of(e), self.left(e));
                    let cond = std::mem::replace(&mut self.in_cond, false);
                    self.lx.next();
                    let i = self.expr(0);
                    self.in_cond = cond;
                    self.expect(T::RBracket, "`]`");
                    self.joins_end(start, self.lx.prev_end, left);
                    let r = self.nodes[i as usize];
                    e = if r.kind == K::Range {
                        // Checking the ends branches.
                        let up = self.up(CF, &[e, i]);
                        self.mk(K::Part, r.op, start, self.lx.prev_end, [e, r.a, r.b], up)
                    } else {
                        let up = self.up(0, &[e, i]);
                        self.risky |= self.may_be_known(i);
                        self.mk(K::Index, 0, start, self.lx.prev_end, [e, i, 0], up)
                    };
                }
                _ => return e,
            }
        }
    }

    /// The `0` of `t.0`, or the `0.1` of `t.0.1`, which looks like one number.
    fn parts(&mut self, mut e: u32, start: u32, left: u32) -> u32 {
        let (mut s, end) = (self.lx.start, self.lx.end);
        let digits = self.src(s, end);
        if !digits.iter().all(|c| c.is_ascii_digit() || *c == b'.') { return self.unexpected("the number of a part") }
        for part in digits.split(|c| *c == b'.') {
            let to = s + part.len() as u32;
            // `t.0.` may go on with a method.
            if !part.is_empty() {
                let up = self.up(0, &[e]);
                self.joins_end(start, to, left);
                e = self.mk(K::Field, 0, start, to, [e, s, to], up);
            } else { self.lx.pos = s as usize - 1; self.lx.end = s - 1; break }
            s = to + 1;
        }
        self.lx.next();
        e
    }
    /// Move what is on `tmp` from `base` on to `extra`: where it is, and how much.
    fn listed(&mut self, base: usize) -> [u32; 2] {
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        [a, n]
    }
    /// `<A, B>` after `::`: the index of the first one in `types`, and how many there are.
    fn angles(&mut self) -> [u32; 2] {
        if self.made.checking { self.arguments(); return [0; 2] }
        if !self.lx.at_angle() { self.unexpected("`<`"); return [0; 2] }
        let start = self.types.len() as u32;
        let mut lives = vec![];
        loop {
            self.lx.next();
            if self.lx.close_angle() { break }
            let from = self.lx.start;
            if self.lx.tok == T::Lifetime {
                // They stand before the types, as rustc asks.
                if self.types.len() as u32 != start { self.stop_unsupported("a lifetime after a type in `::<..>` is not supported; rustc wants the lifetimes first"); return [0; 2] }
                if lives.is_empty() { self.lives_at = (from, self.lx.end) }
                lives.push(self.scope.life(&self.lx, &mut self.diags));
                self.lx.next();
                if self.lx.tok == T::Comma { continue }
                if !self.lx.close_angle() { self.unexpected("`>`"); }
                break;
            }
            // One that is reported elsewhere fits everywhere.
            let t = match crate::written::number(&mut self.lx, &mut self.diags, &self.scope) { Some(n) => n, None => self.whole_ty(true) }.unwrap_or(Type::Open);
            self.types.push((t, (from, self.lx.prev_end)));
            if self.fatal { return [0; 2] }
            if self.lx.tok == T::Comma { continue }
            if !self.lx.close_angle() { self.unexpected("`>`"); }
            break;
        }
        self.lives = lives;
        [start, self.types.len() as u32 - start]
    }
    /// Lifetimes in `::<..>` belong to a type that a path goes on from. Elsewhere they are refused.
    fn no_lives(&mut self) -> bool {
        if self.lives.is_empty() { return false }
        self.lives.clear();
        let d = diag("unsupported", self.lives_at.0, self.lives_at.1, "lifetimes in `::<..>` are supported only for a type that a path goes on from, as in `Name::<'a, T>::new()`; leave them out here".into());
        self.stop(d);
        true
    }

    /// `|a, b| body`, from its first token.
    fn closure(&mut self, moves: bool) -> u32 {
        let start = self.lx.start;
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { return self.too_deep(start) }
        if moves { self.lx.next() }
        let mut words = vec![0, 0, 0];
        let mut list = vec![];
        if self.lx.tok == T::OrOr { self.lx.next() } else {
            if self.lx.tok != T::Or { return self.unexpected("`|`") }
            self.lx.next();
            while self.lx.tok != T::Or && !self.fatal {
                let given = self.given_here();
                let p = self.pattern(false);
                let (op, ty) = if self.lx.tok == T::Colon { self.lx.next(); (self.ty(true), self.types.len() as u32) } else { (NO_TY, 0) };
                let (name, flags, _) = self.loop_variable(p, false, &mut list);
                words.extend(name);
                words.extend([op as u32, ty.wrapping_sub(1), flags as u32]);
                words[0] += 1;
                if given != 0 { self.settle(given, Place::Param) }
                if self.lx.tok == T::Comma { self.lx.next() } else if self.lx.tok != T::Or { self.unexpected("`,` or `|`"); }
            }
            self.lx.next();
        }
        let cond = std::mem::replace(&mut self.in_cond, false);
        let written = self.lx.tok == T::Arrow;
        let mut op = NO_TY;
        if written {
            self.lx.next();
            op = if self.lx.tok == T::Not { self.lx.next(); Prim::Never as u8 } else { self.ty(true) };
            if self.lx.tok != T::LBrace { return self.unexpected("`{`") }
        }
        words[1] = op as u32;
        words[2] = (self.types.len() as u32).wrapping_sub(1);
        self.in_cond = cond;
        let lets = std::mem::replace(&mut self.lets, 0);
        // No jump leaves a closure.
        let around = std::mem::take(&mut self.around);
        let body = if written { self.block(false) } else { self.expr(0) };
        self.nest -= 1;
        if self.fatal { return body }
        self.only_conditions(body, false);
        self.lets = lets;
        self.around = around;
        let body = self.before(&list, body);
        // What jumps in the body does not leave it.
        let mut up = self.up(ASG, &[body]);
        up.flags &= !(JUMP | CF);
        let a = self.extra.len() as u32;
        self.extra.extend(words);
        self.mk(K::Closure, moves as u8, start, self.nodes[body as usize].end, [a, body, NONE], up)
    }

    /// The type `Name::<..>`, which stands before a `::`.
    fn holder(&mut self, at: (u32, u32), lives: Vec<crate::written::Lt>, mut args: Vec<Type>) -> Option<Type> {
        let mut name = crate::written::path(&self.piece(at.0, at.1));
        let (first, rest) = name.split_at(name.find("::").unwrap_or(name.len()));
        if let Some(k) = self.scope.known.iter().rev().find(|k| *k.0 == *first) { name = format!("{}{rest}", k.1).into() }
        let own = self.scope.has_own_result(&name);
        let name = self.scope.type_name(name);
        let holds = match &*name { _ if own => 0, "Vec" | "Option" => 1, "Result" => 2, _ => 0 };
        if holds != 0 && !args.is_empty() && args.len() != holds {
            self.soft("wrong-count", at.0, self.lx.prev_end, format!("`{name}` takes {holds} type{}", if holds == 1 { "" } else { "s" }), None);
            return None;
        }
        if (holds != 0 || &*name == "String") && !lives.is_empty() {
            self.soft("wrong-count", at.0, self.lx.prev_end, format!("`{name}` has no lifetime parameters"), None);
            return None;
        }
        // `Vec::<>` leaves them open.
        let last = if holds > 0 { args.pop().unwrap_or(Type::Open) } else { Type::Open };
        Some(match &*name {
            "Vec" => Type::Vec(Box::new(last)), "Option" => Type::Option(Box::new(last)), "Result" if !own => Type::Result(Box::new((args.pop().unwrap_or(Type::Open), last))),
            _ => Type::Of(Box::new(crate::Of { name, lives, args })),
        })
    }

    /// Move a name and the arguments on `tmp` from `base` to `extra`. Returns
    /// where the arguments are and how many.
    fn named(&mut self, name: [u32; NAME], base: usize, up: &mut Up) -> (u32, u32) {
        for i in base..self.tmp.len() { self.join(up, self.tmp[i]) }
        self.extra.extend(name);
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        (a, n)
    }

    /// `(a, b, ..)`: pushes the arguments on `tmp` and returns where they start.
    fn args(&mut self) -> usize {
        let base = self.tmp.len();
        let cond = std::mem::replace(&mut self.in_cond, false);
        let format = self.lx.tok == T::Comma;
        self.lx.next();
        self.arg_list(format);
        self.in_cond = cond;
        base
    }
    /// The rest of it, up to and with the `)`.
    fn arg_list(&mut self, format: bool) {
        while self.lx.tok != T::RParen && !self.fatal {
            if format {
                self.ends();
                if self.lx.tok == T::RParen { break }
                // A format argument can be named by a keyword, as in `loop = 0`.
                if self.lx.tok == T::Up || (T::As..=T::OtherKw).contains(&self.lx.tok) {
                    let mut next = self.lx.clone();
                    next.next();
                    if next.tok == T::Eq { self.lx.tok = T::Ident }
                }
            }
            let e = if self.lx.tok == T::Hash { self.given_element() } else { self.expr(0) };
            self.tmp.push(e);
            if self.lx.tok == T::Comma {
                self.lx.next();
            } else if self.lx.tok != T::RParen {
                if format { self.ends() }
                if self.lx.tok != T::RParen { self.unexpected("`,` or `)`"); }
            }
        }
        self.lx.next();
    }

    /// `::std::mem::take(..)`
    #[cold]
    fn absolute(&mut self, start: u32) -> u32 {
        crate::written::from_root(&mut self.lx);
        if self.lx.tok != T::Ident { return self.unexpected("an expression") }
        let id = self.name();
        if let Some(n) = self.nodes.get_mut(id as usize) { n.start = start }
        id
    }
    fn primary(&mut self) -> u32 {
        let (start, end) = (self.lx.start, self.lx.end);
        let leaf = Up { flags: 0, depth: 0 };
        let mut label = (NONE, NONE);
        if self.lx.tok == T::Lifetime {
            label = (start, end);
            if matches!(self.src(start, end), b"'static" | b"'_") { self.soft("syntax", start, end, "a label needs a name of its own".into(), None) }
            self.lx.next();
            self.expect(T::Colon, "`:` after the label");
            if !matches!(self.lx.tok, T::While | T::For | T::Loop | T::LBrace) { return self.unexpected("`loop`, `while`, `for` or `{` after the label") }
        }
        match self.lx.tok {
            T::Ident | T::SelfValue | T::SelfType | T::Up => self.name(),
            T::PathSep => self.absolute(start),
            T::Int => self.integer(),
            T::True | T::False => {
                let v = (self.lx.tok == T::True) as u32;
                self.lx.next();
                self.mk(K::Bool, 0, start, end, [v, 0, 0], leaf)
            }
            T::LParen => {
                self.lx.next();
                if self.lx.tok == T::RParen {
                    self.lx.next();
                    return self.mk(K::Unit, 0, start, self.lx.prev_end, [0; 3], leaf);
                }
                let cond = std::mem::replace(&mut self.in_cond, false);
                let given = self.given_here();
                let e = self.expr(0);
                self.in_cond = cond;
                if given != 0 {
                    if self.lx.tok != T::Comma { return self.stop_unsupported("stable Rust has no attributes here") }
                    self.settle_value(given, Place::Element, e);
                    self.is_first_of_tuple();
                }
                if self.lx.tok == T::Comma {
                    self.lx.next();
                    self.tmp.push(e);
                    let base = self.tmp.len() - 1;
                    let cond = std::mem::replace(&mut self.in_cond, false);
                    self.arg_list(false);
                    self.in_cond = cond;
                    let mut up = leaf;
                    for i in base..self.tmp.len() { self.join(&mut up, self.tmp[i]) }
                    let a = self.extra.len() as u32;
                    let n = (self.tmp.len() - base) as u32;
                    self.extra.extend(self.tmp.drain(base..));
                    return self.mk(K::Tuple, 0, start, self.lx.prev_end, [a, n, 0], up);
                }
                self.expect(T::RParen, "`)`");
                let n = &mut self.nodes[e as usize];
                n.flags |= PAREN;
                // A panic in a macro is located at the macro, not its parentheses.
                if self.lx.marked { self.in_parentheses(start, e) } else if !matches!(n.kind, K::Panic | K::Assert | K::AssertCmp) {
                    n.start = start;
                    n.end = self.lx.prev_end;
                }
                e
            }
            // A loop that ends in a `break` with the value of the block.
            T::LBrace if label.0 != NONE => {
                self.around.push((label.0, label.1, true));
                let b = self.block(false);
                self.around.pop();
                let (Node { start: s, end: e, .. }, up) = (self.nodes[b as usize], self.up(CF | JUMP, &[b]));
                let b = self.mk(K::Break, 0, s, e, [b, 0, 0], up);
                let up = self.up(CF, &[b]);
                self.mk(K::Loop, BLOCK, start, e, [b, 0, 0], up)
            }
            T::LBrace => self.block(false),
            T::If => self.if_expr(),
            T::While => {
                self.lx.next();
                self.around.push((label.0, label.1, false));
                let c = self.condition();
                let b = self.block(false);
                self.around.pop();
                let up = self.up(CF, &[c, b]);
                self.mk(K::While, 0, start, self.lx.prev_end, [c, b, 0], up)
            }
            T::For => self.for_loop(label),
            T::LBracket => self.array(false),
            T::Float => {
                let s = self.src(start, end);
                self.lx.next();
                let found = if self.allows & crate::certain::CUT != 0 { lex::cut_float(s) } else { lex::parse_float(s) };
                match found {
                    Ok((v, suffix)) => {
                        let op = suffix.map_or(NO_TY, |p| p as u8);
                        self.mk(K::Float, op, start, end, [v as u32, (v >> 32) as u32, 0], leaf)
                    }
                    Err((code, msg)) => { self.soft(code, start, end, msg, None); self.err(start, end) }
                }
            }
            T::Loop => {
                self.lx.next();
                self.around.push((label.0, label.1, false));
                let b = self.block(false);
                self.around.pop();
                let up = self.up(CF, &[b]);
                self.mk(K::Loop, 0, start, self.lx.prev_end, [b, 0, 0], up)
            }
            T::Str => {
                if self.lx.src[start as usize] == b'b' {
                    let bytes = self.byte_string(start, end);
                    self.lx.next();
                    let len = bytes.len() as u32;
                    self.trees.push(Tree::Link(Tree::Bytes(bytes).into()).into());
                    return self.mk(K::Table, 0, start, end, [self.trees.len() as u32 - 1, len, 0], leaf);
                }
                let s = self.unquote(start, end);
                self.lx.next();
                let s = self.string(s);
                self.mk(K::Str, 0, start, end, [s, 0, 0], leaf)
            }
            T::Char => {
                let byte = self.lx.src[start as usize] == b'b';
                let c = self.character(start + byte as u32, end, byte);
                self.lx.next();
                match c {
                    Some(c) if byte => self.mk(K::Lit, Prim::U8 as u8, start, end, [c, 0, 0], leaf),
                    Some(c) => self.mk(K::Char, 0, start, end, [c, 0, 0], leaf),
                    None => self.err(start, end),
                }
            }
            T::Match => self.match_expr(),
            T::Const => self.stop_unsupported("`const` blocks are not supported; declare a `const NAME: T = ..;` item or write the expression directly"),
            T::OtherKw if self.is_unsafe_block() => { self.lx.next(); self.block(false) }
            T::OtherKw => {
                let w = text(&self.lx);
                let m: std::borrow::Cow<'static, str> = match w {
                    b"unsafe" => "`unsafe` is not supported; Tovi has no unsafe code and no replacement for it".into(),
                    b"async" | b"await" => "`async` is not supported; Tovi has no async runtime, so write ordinary synchronous functions instead".into(),
                    b"extern" => "`extern` is not supported; Tovi has no FFI or C ABI, so there is no replacement".into(),
                    _ => format!("`{}` is not supported", String::from_utf8_lossy(w)).into(),
                };
                self.stop_unsupported(&m)
            }
            T::Underscore => {
                let d = "`_` is not a value; to discard one, write `let _ = ..`".into();
                let next_eq = self.lx.ahead();
                let fix = (next_eq.starts_with(b"=") && !next_eq.starts_with(b"=="))
                    .then(|| insert(start, "let ", "use `let`"));
                if fix.is_some() { return self.stop(diag_fix("unsupported", start, end, d, fix)) }
                self.lx.next();
                self.blank("unsupported", start, end, d)
            }
            T::Lt | T::Shl => self.qualified(start, end, leaf),
            T::Open => self.group(),
            _ => self.unexpected("an expression"),
        }
    }
    /// `<T as Trait>::name`. Apart, because `primary` is on the stack once for each level of what stands in each other.
    #[inline(never)]
    fn qualified(&mut self, start: u32, end: u32, leaf: Up) -> u32 {
        let Some((name, typed)) = self.qualified_name(start) else { return self.err(start, end) };
        if self.lx.tok != T::LParen {
            let a = self.extra.len() as u32;
            self.extra.extend(name);
            self.extra.extend(typed);
            return if typed[1] > 0 { self.mk(K::Long, TYPED, start, self.lx.prev_end, [a, 0, 0], leaf) } else { self.mk(K::Long, 0, start, name[3], [a, 0, 0], leaf) };
        }
        let base = self.args();
        let mut up = leaf;
        let (a, n) = self.named(name, base, &mut up);
        if typed[1] > 0 { self.extra.extend(typed) }
        self.mk(K::Call, if typed[1] > 0 { TYPED } else { 0 }, start, self.lx.prev_end, [start, a, n], up)
    }
    /// All of it before a `(`, and where the types in `::<..>` after the name are. None after an error.
    pub(super) fn qualified_name(&mut self, start: u32) -> Option<([u32; NAME], [u32; 2])> {
        self.lx.at_angle();
        self.lx.next();
        let t = self.whole_ty(true)?;
        let of = if self.lx.tok == T::As {
            self.lx.next();
            if self.made.checking { self.a_path(); None } else { match crate::written::trait_ref(&mut self.lx, &mut self.diags, &mut self.scope, 0) { Some(of) => Some(of), None => { self.fatal = true; return None } } }
        } else { None };
        if !self.lx.close_angle() { self.unexpected("`>`"); return None }
        let at = (start, self.lx.prev_end);
        if self.lx.tok != T::PathSep { self.unexpected("`::`"); return None }
        self.lx.next();
        let (mut s, mut e, mut hash) = (self.lx.start, self.lx.end, self.lx.hash);
        if self.lx.tok != T::Ident { self.unexpected("a name"); return None }
        self.lx.next();
        let (mut t, mut of, mut at, mut typed) = (t, of, at, [0; 2]);
        let mut listed = false;
        while self.lx.tok == T::PathSep && typed[1] == 0 {
            self.lx.next();
            if self.lx.tok == T::Ident { listed = false } else if std::mem::replace(&mut listed, true) { self.unexpected("a name"); return None }
            if self.lx.tok != T::Ident { typed = self.angles(); if self.fatal || self.no_lives() { return None } continue }
            let name = String::from_utf8_lossy(self.src(s, e)).into();
            t = if of.is_some() { Type::Assoc(Box::new((t, of.take(), name))) } else if self.made.checking { t } else if let Some(t) = self.type_in(t, (start, s, e)) { t } else { return None };
            at.1 = e;
            (s, e, hash) = (self.lx.start, self.lx.end, self.lx.hash);
            self.lx.next();
        }
        // The trait is the name of an associated type that is empty.
        let t = if let Some(of) = of { Type::Assoc(Box::new((t, Some(of), "".into()))) } else { t };
        self.types.push((t, at));
        let name = [self.types.len() as u32 - 1, IN_TYPES, s, e, hash];
        Some((name, typed))
    }

    pub fn lit_value(&self, n: Node) -> u128 {
        if n.c == 0 { (n.a as u64 | (n.b as u64) << 32) as u128 } else { self.big[(n.c - 1) as usize] }
    }
    pub fn store_big(&mut self, v: u128) -> [u32; 3] {
        if v <= u64::MAX as u128 {
            [v as u32, (v >> 32) as u32, 0]
        } else {
            self.big.push(v);
            [v as u32, (v >> 32) as u32, self.big.len() as u32]
        }
    }
    #[inline]
    fn integer(&mut self) -> u32 {
        let (start, end) = (self.lx.start, self.lx.end);
        let s = self.src(start, end);
        self.lx.next();
        if let [digit @ b'0'..=b'9'] = s {
            return self.mk(K::Lit, NO_TY, start, end, [(digit - b'0') as u32, 0, 0], Up { flags: 0, depth: 0 });
        }
        self.int(s, start, end)
    }

    fn int(&mut self, s: &[u8], start: u32, end: u32) -> u32 {
        let (v, suffix) = match lex::parse_int(s) {
            Ok(x) => x,
            Err((code, msg)) => {
                self.soft(code, start, end, msg.into(), None);
                return self.err(start, end);
            }
        };
        let mut op = NO_TY;
        if !suffix.is_empty() {
            match prim(suffix) {
                Some(t) if t != Prim::Bool => op = t as u8,
                _ => {
                    let x = String::from_utf8_lossy(suffix);
                    let known = matches!(suffix, b"f16" | b"f128");
                    let code = if known { "unsupported" } else { "bad-literal" };
                    let m = if known { format!("type `{x}` is not supported; use f32 or f64") } else { format!("`{x}` is not a number suffix") };
                    self.soft(code, start, end, m, None);
                    return self.err(start, end);
                }
            }
            if op == Prim::F64 as u8 || op == Prim::F32 as u8 {
                // Only `0b1f64`/`0b1f32` and `0o1f64`/`0o1f32` get here, which Rust rejects.
                let name = if op == Prim::F32 as u8 { "f32" } else { "f64" };
                self.soft("bad-literal", start, end, format!("an {name} must be written in decimal"), None);
                return self.err(start, end);
            }
        }
        let abc = self.store_big(v);
        self.mk(K::Lit, op, start, end, abc, Up { flags: 0, depth: 0 })
    }

    /// What a `break` or `continue` leaves: how many loops there are in between, and 1 if it has a label.
    fn target(&mut self, what: &str) -> (u32, u8) {
        if self.lx.tok != T::Lifetime {
            if let Some((s, e, true)) = self.around.last().copied() {
                let (at, m) = (self.lx.prev_end, format!("in a block with a label, a `{what}` needs one too, such as `{}`", String::from_utf8_lossy(self.src(s, e))));
                self.soft("jump-needs-label", at - what.len() as u32, at, m, None);
            }
            return (0, 0);
        }
        let (start, end) = (self.lx.start, self.lx.end);
        self.lx.next();
        if self.lx.tok == T::Colon {
            self.unexpected("a value; put what has a label of its own in parentheses");
            return (0, 1);
        }
        let name = self.src(start, end);
        let found = self.around.iter().rev().position(|l| l.0 != NONE && self.src(l.0, l.1) == name && self.sees(start, l.0));
        let shown = String::from_utf8_lossy(name).into_owned();
        match found {
            Some(i) if what == "continue" && self.around[self.around.len() - 1 - i].2 => {
                self.soft("continue-block", start, end, format!("`{shown}` is a block, which `continue` cannot begin again; use `break`"), None);
                (0, 1)
            }
            Some(i) => (i as u32, 1),
            None => {
                self.soft("unknown-label", start, end, format!("there is no label `{shown}` around this; a closure cannot jump to one outside of it"), None);
                (0, 1)
            }
        }
    }

    /// The condition of `if` or `while`.
    fn condition(&mut self) -> u32 {
        let lets = std::mem::replace(&mut self.lets, 0);
        let e = self.cond();
        self.only_conditions(e, true);
        self.lets = lets;
        e
    }
    /// Such a condition, or the value after `match`: a `{` ends it.
    fn cond(&mut self) -> u32 {
        let old = std::mem::replace(&mut self.in_cond, true);
        let e = self.expr(0);
        self.in_cond = old;
        e
    }

    fn if_expr(&mut self) -> u32 {
        // Collect `if c {..} else if c {..} ..` in a loop, then link it from the end.
        let base = self.tmp.len();
        let mut last = NONE;
        loop {
            let start = self.lx.start;
            self.lx.next();
            let c = self.condition();
            let t = self.block(false);
            self.tmp.extend([start, c, t]);
            if self.lx.tok != T::Else { break }
            self.lx.next();
            if self.lx.tok == T::If { continue }
            last = self.block(false);
            break;
        }
        let end = self.lx.prev_end;
        while self.tmp.len() >= base + 3 {
            let n = self.tmp.len();
            let [start, c, t] = [self.tmp[n - 3], self.tmp[n - 2], self.tmp[n - 1]];
            self.tmp.truncate(n - 3);
            let mut up = self.up(CF, &[c, t]);
            if last != NONE {
                // Later passes loop over `else if`, so it adds no depth.
                let l = &self.nodes[last as usize];
                up.flags |= l.flags & UP;
                up.depth = up.depth.max(l.depth.saturating_add((l.kind != K::If) as u8));
            }
            last = self.mk(K::If, 0, start, end, [c, t, last], up);
        }
        last
    }

    /// `for i in a..b {..}`, `a..=b` or an array.
    fn for_loop(&mut self, label: (u32, u32)) -> u32 {
        let start = self.lx.start;
        self.lx.next();
        let p = self.pattern(true);
        self.expect(T::In, "`in`");
        let old = std::mem::replace(&mut self.in_cond, true);
        // Tighter than `..`, so that it ends there.
        let mut from = self.expr(3);
        let (mut op, mut to) = (range::OTHER, NONE);
        if self.lx.tok == T::DotDot {
            op = match text(&self.lx) { b".." => range::OPEN, b"..=" => range::CLOSED, _ => return self.unexpected("`..` or `..=`") };
            self.lx.next();
            // One without an end is an iterator like others.
            if self.lx.tok == T::LBrace {
                if op == range::CLOSED { return self.unexpected("the end of the range") }
                let up = self.up(0, &[from]);
                let start = self.nodes[from as usize].start;
                from = self.mk(K::Range, range::OPEN, start, self.lx.prev_end, [from, NONE, 0], up);
                op = range::OTHER;
            } else { to = self.expr(3) }
        }
        self.in_cond = old;
        let (var, first, flags, list) = self.loop_pattern(p, from);
        self.around.push((label.0, label.1, false));
        let body = self.block(false);
        self.around.pop();
        let body = self.before(&list, body);
        let mut up = self.up(flags | CF, &[from, body]);
        if to != NONE { self.join(&mut up, to) }
        let a = self.extra.len() as u32;
        self.extra.extend(var);
        self.extra.push(to);
        self.extra.extend(first);
        self.mk(K::For, op, start, self.lx.prev_end, [a, from, body], up)
    }

    /// `[a, b, ..]` or `[value; count]`.
    /// `vec`: it is the list of a `vec!`, whose length is no constant.
    fn array(&mut self, vec: bool) -> u32 {
        let start = self.lx.start;
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        let base = self.tmp.len();
        self.ends();
        while self.lx.tok != T::RBracket && !self.fatal {
            let e = if self.lx.tok == T::Hash { self.given_element() } else { self.expr(0) };
            self.ends();
            if self.lx.tok == T::Semi && self.tmp.len() == base {
                self.lx.next();
                // The length of an array is a constant of its own: no lifetime of the function or `impl` can be named in it.
                let lives = if vec { None } else { Some(std::mem::take(&mut self.scope.gen_.lives)) };
                let n = self.expr(0);
                if let Some(lives) = lives { self.scope.gen_.lives = lives }
                self.ends();
                self.expect(T::RBracket, "`]`");
                self.in_cond = cond;
                // Filling it may take a loop.
                let up = self.up(CF, &[e, n]);
                return self.mk(K::Repeat, 0, start, self.lx.prev_end, [e, n, 0], up);
            }
            self.tmp.push(e);
            if self.lx.tok == T::Comma {
                self.lx.next();
                self.ends();
            } else if self.lx.tok != T::RBracket {
                self.unexpected("`,` or `]`");
            }
        }
        self.lx.next();
        self.in_cond = cond;
        let mut up = Up { flags: 0, depth: 0 };
        for i in base..self.tmp.len() { self.join(&mut up, self.tmp[i]) }
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        self.mk(K::Array, 0, start, self.lx.prev_end, [a, n, 0], up)
    }

    /// An identifier: variable, call, macro, struct literal or path.
    fn name(&mut self) -> u32 { self.name_in(false) }
    /// `whole`: it is a path from a macro, which does not go on after its group.
    #[inline]
    fn name_in(&mut self, whole: bool) -> u32 {
        let (start, end, hash) = (self.lx.start, self.lx.end, self.lx.hash);
        let first = self.lx.tok;
        self.lx.next();
        if !whole && first != T::Up && !matches!(self.lx.tok, T::PathSep | T::LParen | T::Not | T::LBrace) {
            return self.mk(K::Path, 0, start, end, [start, end, hash], Up { flags: 0, depth: 0 });
        }
        self.rest_of_name(whole, first, start, end, hash)
    }

    fn rest_of_name(&mut self, whole: bool, first: T, start: u32, mut end: u32, hash: u32) -> u32 {
        let (mut name, mut typed) = ([0, 0, start, end, hash], [0; 2]);
        if self.lx.tok == T::PathSep {
            let Some(path) = self.path_after(first, start, end, hash) else { return self.err(start, end) };
            (name, typed) = path;
            end = name[3];
            if self.lx.tok == T::Not {
                if self.strips() { return self.passed_over(start, start) }
                let of: Vec<u8> = self.piece(start, name[1]).iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
                let core = !matches!(self.src(name[2], end), b"println" | b"print" | b"eprintln" | b"eprint" | b"format" | b"vec" | b"thread_local");
                if of == b"std" || of == b"core" && core { return self.macro_call(start, name[2], end) }
                return self.stop_unsupported("this path of a macro is not supported; use the bare name")
            }
        }
        let long = name[1] != 0;
        if whole {
            if self.lx.tok != T::Close { return self.unexpected("the end of the path that the macro got") }
            self.lx.next();
        }
        match self.lx.tok {
            T::LBrace | T::Not | T::PathSep if whole => self.unexpected("an operator or the end"),
            T::LParen if long || matches!(first, T::Ident | T::SelfType) => {
                let base = self.args();
                let mut up = Up { flags: 0, depth: 0 };
                let (a, n) = self.named(name, base, &mut up);
                if typed[1] > 0 { self.extra.extend(typed) }
                self.mk(K::Call, if typed[1] > 0 { TYPED } else { 0 }, start, self.lx.prev_end, [start, a, n], up)
            }
            T::Not if first == T::Ident => self.macro_call(start, start, end),
            T::LBrace if !self.in_cond && (long || first != T::SelfValue) => self.struct_literal(start, name, typed),
            T::LBrace if (long || first != T::SelfValue) && self.looks_like_fields(start) => {
                let d = diag("syntax", start, end, "a struct literal in a condition needs parentheses around it".into());
                self.stop(d)
            }
            _ if long || typed[1] > 0 => {
                let end = if typed[1] > 0 && !whole { self.lx.prev_end } else { end };
                let a = self.extra.len() as u32;
                self.extra.extend(name);
                self.extra.extend(typed);
                self.mk(K::Long, if typed[1] > 0 { TYPED } else { 0 }, start, end, [a, 0, 0], Up { flags: 0, depth: 0 })
            }
            _ if first == T::Up => self.unexpected("`::`"),
            _ => self.mk(K::Path, 0, start, end, [start, end, hash], Up { flags: 0, depth: 0 }),
        }
    }

    /// The path that goes on with the `::` after its first name, and where the types in `::<..>` at its end are. None after an error.
    fn path_after(&mut self, first: T, start: u32, mut end: u32, mut hash: u32) -> Option<([u32; NAME], [u32; 2])> {
        let mut name = [start, 0, start, end, hash];
        let mut typed = [0; 2];
        // A path from a type that is more than a name.
        let param = self.scope.gen_.types.iter().position(|t| t.as_bytes() == self.src(start, end));
        let mut of = if first == T::SelfType { self.scope.this.clone() } else { param.map(|i| Type::Param(i as u8)) };
        // Is the last part of the path a name that stands after `of`?
        let (mut inner, mut listed, mut empty) = (false, false, false);
        while self.lx.tok == T::PathSep {
            let before = name[1];
            name[1] = end;
            self.lx.next();
            if !std::mem::take(&mut listed) && self.lx.at_angle() {
                let list = self.angles();
                listed = true;
                if self.fatal { return None }
                if self.lx.tok != T::PathSep { if self.no_lives() { return None } (typed, name[1]) = (list, before); break }
                if self.made.checking { continue }
                // `Name::<'a, T>::..`
                let args: Vec<Type> = self.types.drain(list[0] as usize..).map(|t| t.0).collect();
                let lives = std::mem::take(&mut self.lives);
                // `Self::<>` is `Self`.
                if first == T::SelfType && name[2] == start { if !args.is_empty() || !lives.is_empty() { self.types_of_self(start) } }
                // `Name::<>::f` says as little as `Name::f`: the types stay open, also those that have a default.
                else if args.is_empty() && lives.is_empty() { empty = true; continue }
                else {
                    if args.is_empty() { self.bare.push(start) }
                    of = Some(self.holder((start, end), lives, args)?);
                }
                inner = false;
                continue;
            }
            if inner && let Some(t) = of.take() { of = Some(self.type_in(t, (start, name[2], end))?) }
            inner = true;
            // The brackets would stand within what is before the last name.
            if std::mem::take(&mut empty) && let rest = self.lx.ahead() && rest.starts_with(b"::") && !rest[2..].trim_ascii_start().starts_with(b"<") { self.stop_unsupported("`::<>` is only supported before the last name of a path; leave it out"); return None }
            if self.lx.tok != T::Ident && !crate::written::goes_up(&self.lx, &crate::written::path(&self.piece(start, end))) { self.stop_unsupported("this kind of path is not supported"); return None }
            (name[2], end, hash) = (self.lx.start, self.lx.end, self.lx.hash);
            self.lx.next();
        }
        // Only types stand after the name.
        if name[1] == 0 {
            if first == T::SelfType && typed[1] > 0 { self.types_of_self(start) }
            return Some(([0, 0, start, end, hash], typed));
        }
        if let Some(t) = of {
            self.types.push((t, (start, name[1])));
            (name[0], name[1]) = (self.types.len() as u32 - 1, IN_TYPES);
        }
        (name[3], name[4]) = (end, hash);
        Some((name, typed))
    }

    /// Say of the types in `bare` that all their arguments are open.
    #[cold]
    pub fn leave_open(&mut self, sigs: &crate::Sigs, std: bool) {
        for (t, at) in &mut self.types {
            if self.bare.contains(&at.0) && let Type::Of(of) = t && of.args.is_empty()
                && let Some((_, crate::Sig::Struct(crate::StructSig { generics: Some(g), .. }) | crate::Sig::Alias(crate::AliasSig { generics: Some(g), .. }))) = sigs.look(&of.name, std) {
                of.args = vec![Type::Open; g.types.len()];
            }
        }
    }

    #[cold]
    fn types_of_self(&mut self, start: u32) {
        self.soft("wrong-count", start, self.lx.prev_end, "type arguments are not allowed after `Self`, which has its own already; write only `Self`".into(), None);
    }

    /// `Self::T` or `X::T` before another `::`, where the first part is `t`: the type that a trait calls `T`.
    /// `at`: where all of it begins, and where the name does and ends.
    fn type_in(&mut self, t: Type, (start, from, to): (u32, u32, u32)) -> Option<Type> {
        let own = self.scope.this.as_ref() == Some(&t) && self.raw(start, from).starts_with(b"Self");
        // Rust looks for it only in the trait around, or in what the bounds of a parameter say.
        if !matches!(t, Type::Param(_)) && !(own && self.scope.of.is_some()) {
            let name = String::from_utf8_lossy(self.src(from, to));
            self.stop(diag("ambiguous-type", start, to, format!("Rust wants to know here which trait has the type `{name}`; write it, as in `<Name as Trait>::{name}`")));
            return None;
        }
        Some(Type::Assoc(Box::new((t, self.scope.of.as_ref().filter(|_| own).map(crate::written::TraitRef::or_above), String::from_utf8_lossy(self.src(from, to)).into()))))
    }

    /// Does `Name { a: ` stand here, with the `{` as the current token?
    fn looks_like_fields(&self, name: u32) -> bool {
        let s = self.lx.src;
        if !s[name as usize].is_ascii_uppercase() { return false }
        let rest = self.lx.ahead();
        let n = rest.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
        let rest = rest[n..].trim_ascii_start();
        n > 0 && rest.first() == Some(&b':') && rest.get(1) != Some(&b':')
    }

    /// `Name { a: 1, b }` from its `{`. `typed`: the type arguments before that.
    fn struct_literal(&mut self, start: u32, name: [u32; NAME], typed: [u32; 2]) -> u32 {
        self.lx.next();
        let base = self.tmp.len();
        let mut up = Up { flags: 0, depth: 0 };
        let mut rest = NONE;
        while self.lx.tok != T::RBrace && !self.fatal {
            if self.lx.tok == T::DotDot {
                let from = self.lx.start;
                self.lx.next();
                rest = if self.lx.tok == T::RBrace { self.blank("syntax", from, self.lx.prev_end, "expected an expression".into()) } else { self.expr(0) };
                self.join(&mut up, rest);
                if self.lx.tok != T::RBrace {
                    // The enclosing list must never see field offsets as node ids.
                    self.tmp.truncate(base);
                    return self.unexpected(if self.lx.tok == T::Comma { "`}`, since nothing may follow what gives the other fields" } else { "`}`" });
                }
                break;
            }
            let given = self.given_here();
            // The fields of `struct A(i32, i32)` are called `0` and `1`.
            let number = self.lx.tok == T::Int;
            if self.lx.tok != T::Ident && !number {
                self.tmp.truncate(base);
                return self.unexpected("a field name");
            }
            let (s, e, hash) = (self.lx.start, self.lx.end, self.lx.hash);
            self.lx.next();
            if number && self.lx.tok != T::Colon {
                self.tmp.truncate(base);
                return self.unexpected("`:`");
            }
            let value = if self.lx.tok == T::Colon {
                self.lx.next();
                self.expr(0)
            } else {
                self.mk(K::Path, 0, s, e, [s, e, hash], Up { flags: 0, depth: 0 })
            };
            self.join(&mut up, value);
            self.tmp.extend([s, e, hash, value]);
            if given != 0 { self.settle(given, Place::Init) }
            if self.lx.tok == T::Comma {
                self.lx.next();
            } else if self.lx.tok != T::RBrace {
                self.unexpected("`,` or `}`");
            }
        }
        self.lx.next();
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32 / 4;
        self.extra.extend(name);
        self.extra.extend(self.tmp.drain(base..));
        if rest != NONE { self.extra.push(rest) }
        let args = if typed[1] > 0 { self.extra.extend(typed); self.extra.len() as u32 - 2 } else { NONE };
        self.mk(K::Struct, if rest != NONE { REST } else { 0 }, start, self.lx.prev_end, [a, n, args], up)
    }
    /// The `..value` of a struct literal, and those of its `count` fields that come from it.
    pub fn rest_of(&self, n: Node, count: u32) -> Option<(u32, Vec<u32>)> {
        if n.op & REST == 0 { return None }
        let first = n.a as usize + NAME;
        let given = |k: &u32| (0..n.b as usize).any(|i| self.extra[first + i * 4 + 2] == *k);
        Some((self.extra[first + n.b as usize * 4], (0..count).filter(|k| !given(k)).collect()))
    }

    // -------------------------------------------- Macros

    /// `start`: where its path begins.
    fn macro_call(&mut self, start: u32, name_at: u32, name_end: u32) -> u32 {
        if self.strips() { return self.passed_over(start, name_at) }
        let name = self.src(name_at, name_end);
        let mut only_debug = false;
        let mac = match name {
            b"println" => Macro::Print(print::STDOUT, true),
            b"print" => Macro::Print(print::STDOUT, false),
            b"eprintln" => Macro::Print(print::STDERR, true),
            b"eprint" => Macro::Print(print::STDERR, false),
            b"format" => Macro::Print(print::STRING, false),
            b"write" => Macro::Print(print::ARGS, false),
            b"writeln" => Macro::Print(print::ARGS, true),
            b"panic" => Macro::Panic("explicit panic", ""),
            b"unreachable" => Macro::Panic("internal error: entered unreachable code", "internal error: entered unreachable code: "),
            b"todo" => Macro::Panic("not yet implemented", "not yet implemented: "),
            b"unimplemented" => Macro::Panic("not implemented", "not implemented: "),
            b"assert" => Macro::Assert,
            b"assert_eq" => Macro::AssertCmp(CMP),
            b"assert_ne" => Macro::AssertCmp(CMP + 1),
            b"vec" => Macro::Vec,
            b"matches" => Macro::Matches,
            b"cfg" => Macro::Cfg,
            b"debug_assert" => { only_debug = true; Macro::Assert }
            b"debug_assert_eq" => { only_debug = true; Macro::AssertCmp(CMP) }
            b"debug_assert_ne" => { only_debug = true; Macro::AssertCmp(CMP + 1) }
            _ => {
                let bang = self.lx.end;
                self.lx.next();
                skip_group(&mut self.lx);
                let m = match name {
                    // The expansion knows it.
                    b"format_args" => "`format_args!` is not supported here; use `format!`".into(),
                    b"env" | b"option_env" => format!("`{}!` is not supported here; read environment variables at run time with `std::env::var` instead", String::from_utf8_lossy(name)),
                    b"thread_local" => "macro `thread_local!` is not supported; Tovi is single-threaded, so pass `&mut` or use a local variable instead".into(),
                    _ => format!("macro `{}!` is not supported", String::from_utf8_lossy(name)),
                };
                self.soft("unsupported", start, bang, m, None);
                return self.err(start, self.lx.prev_end);
            }
        };
        self.lx.next();
        let around = self.closer;
        self.closer.0 = NONE;
        let usual = if let Macro::Vec = mac { T::LBracket } else { T::LParen };
        if self.lx.tok != usual && !self.opened(usual) { return self.err(start, name_end) }
        let id = self.macro_of(mac, start);
        self.closer = around;
        if only_debug { self.if_debug(id, start, name_end) } else { id }
    }

    /// The bracket behind the `!` of a macro, which is not the usual one. Any of the three will do, and is taken for that,
    /// as is the one that closes it: see `ends`.
    #[cold]
    fn opened(&mut self, usual: T) -> bool {
        let (open, close) = match self.lx.tok {
            T::LParen => (b'(', b')'),
            T::LBracket => (b'[', b']'),
            T::LBrace => (b'{', b'}'),
            _ => { self.unexpected(if usual == T::LParen { "`(`" } else { "`[`" }); return false }
        };
        debug_assert_eq!(self.lx.src[self.lx.start as usize], open);
        let mut lx = self.lx.clone();
        skip_group(&mut lx);
        let end = lx.prev_end - 1;
        if matches!(lx.tok, T::Bad) || self.lx.src[end as usize] != close { self.unexpected("the bracket that closes this"); return false }
        self.closer = (end, if usual == T::LParen { T::RParen } else { T::RBracket });
        self.lx.tok = usual;
        true
    }
    /// Is this the bracket that closes the macro? Then it is taken for the usual one.
    #[inline]
    fn ends(&mut self) { if self.lx.start == self.closer.0 && self.lx.tok != T::Eof { self.lx.tok = self.closer.1 } }

    /// `if cfg!(debug_assertions) { .. }`, which is what the macros for debug builds are in Rust.
    fn if_debug(&mut self, id: u32, start: u32, name_end: u32) -> u32 {
        if self.nodes[id as usize].kind == K::Err { return id }
        self.nodes[id as usize].flags |= SEMI;
        let (end, a) = (self.lx.prev_end, self.extra.len() as u32);
        self.extra.push(id);
        let up = self.up(0, &[id]);
        let then = self.mk(K::Block, 0, start, end, [a, 1, NONE], up);
        let cond = self.mk(K::Bool, IF_DEBUG, start, name_end, [1, 0, 0], Up { flags: 0, depth: 0 });
        let up = self.up(CF, &[cond, then]);
        self.mk(K::If, 0, start, end, [cond, then, NONE], up)
    }
    /// `cfg!(..)`, from its `(`.
    fn cfg(&mut self, start: u32) -> u32 {
        use crate::cfg::*;
        self.lx.next();
        let from = self.lx.start;
        let found = condition(&mut self.lx, 0);
        self.ends();
        if self.lx.tok == T::Comma { self.lx.next(); self.ends() }
        let leaf = Up { flags: 0, depth: 0 };
        let is = match found {
            Err(m) => { let d = diag("unsupported", from, self.lx.end.max(from), format!("this `cfg!(..)` is not supported: {m}")); return self.stop(d) }
            Ok(_) if self.lx.tok != T::RParen => return self.unexpected("`)`"),
            Ok(is) => is,
        };
        self.lx.next();
        let end = self.lx.prev_end;
        match is {
            0 | ALWAYS => self.mk(K::Bool, 0, start, end, [(is != 0) as u32, 0, 0], leaf),
            DEBUG => self.mk(K::Bool, IS_DEBUG, start, end, [1, 0, 0], leaf),
            _ if is == ALWAYS & !DEBUG => {
                let a = self.mk(K::Bool, IS_DEBUG, start, end, [1, 0, 0], leaf);
                let up = self.up(0, &[a]);
                self.mk(K::Not, 0, start, end, [a, 0, 0], up)
            }
            _ => { let d = diag("unsupported", start, end, "`cfg!(test)` is not supported, since programs and tests share their functions; put what is only for tests in a `#[cfg(test)] mod`".into()); self.stop(d) }
        }
    }

    fn macro_of(&mut self, mac: Macro, start: u32) -> u32 {
        match mac {
            Macro::Vec => {
                let id = self.array(true);
                let n = &mut self.nodes[id as usize];
                if n.kind != K::Err { (n.op, n.start) = (VEC, start) }
                id
            }
            Macro::Cfg => self.cfg(start),
            Macro::Matches => self.matches(start),
            Macro::Print(op, newline) => self.print(start, op, newline),
            Macro::Panic(whole, before) => {
                let (id, msg) = self.message(start, whole, before);
                if id != NONE { return id }
                self.mk(K::Panic, 0, start, self.lx.prev_end, [0, 0, msg], Up { flags: CF, depth: 0 })
            }
            Macro::Assert => {
                let Some([cond]) = self.operands(start, "`assert!` needs a condition") else { return self.err(start, start) };
                let n = self.nodes[cond as usize];
                let (id, msg) = if self.lx.tok == T::Comma && !self.last_comma() { self.message(start, "", "") } else {
                    let shown = format!("assertion failed: {}", stringify(&self.lx.src[n.start as usize..n.end as usize]));
                    self.close();
                    (NONE, self.string(shown))
                };
                if self.fatal { return self.err(start, start) }
                let up = if id == NONE { self.up(CF, &[cond]) } else { self.up(CF, &[cond, id]) };
                self.mk(K::Assert, 0, start, self.lx.prev_end, [cond, id, msg], up)
            }
            Macro::AssertCmp(op) => {
                let Some([a, b]) = self.operands(start, "this macro needs two values to compare") else { return self.err(start, start) };
                let id = if self.lx.tok == T::Comma && !self.last_comma() { self.print_from(start, print::PANIC, false, "") } else { self.close(); NONE };
                if self.fatal { return self.err(start, start) }
                let up = if id == NONE { self.up(CF, &[a, b]) } else { self.up(CF, &[a, b, id]) };
                self.mk(K::AssertCmp, op, start, self.lx.prev_end, [a, b, id], up)
            }
        }
    }

    /// The first `N` arguments of an assertion, up to the comma or parenthesis after them.
    fn operands<const N: usize>(&mut self, start: u32, missing: &str) -> Option<[u32; N]> {
        let cond = std::mem::replace(&mut self.in_cond, false);
        let mut list = [NONE; N];
        for e in &mut list {
            // What ended the one before.
            let closed = self.lx.tok == T::RParen;
            if !closed { self.lx.next(); self.ends() }
            if self.lx.tok == T::RParen {
                self.stop(diag("wrong-argument-count", start, self.lx.end, missing.into()));
                return None;
            }
            *e = self.expr(0);
            self.ends();
            if !self.fatal && !matches!(self.lx.tok, T::Comma | T::RParen) { self.unexpected("`,` or `)`"); }
            if self.fatal { return None }
        }
        self.in_cond = cond;
        Some(list)
    }
    /// The `)` that ends a macro, perhaps after a comma.
    fn close(&mut self) {
        if self.lx.tok == T::Comma { self.lx.next(); self.ends() }
        self.expect(T::RParen, "`)`");
    }

    /// The message of a panic, from the token before it to the `)` after it: a Print
    /// node, or NONE and a string if no values are in it.
    fn message(&mut self, start: u32, default: &str, before: &str) -> (u32, u32) {
        let (nodes, strs) = (self.nodes.len(), self.strs.len());
        if self.lx.tok == T::LParen && self.last_comma() {
            self.lx.next();
            self.lx.next();
            return (NONE, self.string(default.into()));
        }
        let id = self.print_from(start, print::PANIC, false, before);
        let n = self.nodes[id as usize];
        if n.kind != K::Print || n.b > 0 { return (id, 0) }
        // Only text, in at most one piece for each string.
        self.nodes.truncate(nodes);
        let text: String = self.strs.drain(strs..).collect();
        (NONE, self.string(text))
    }

    fn string(&mut self, s: String) -> u32 {
        self.strs.push(s);
        self.strs.len() as u32 - 1
    }

    /// Is the current token directly followed by the `)` of the macro?
    fn last_comma(&self) -> bool {
        let rest = self.lx.ahead();
        if self.closer.0 == NONE { rest.starts_with(b")") } else { self.lx.src.len() - rest.len() == self.closer.0 as usize }
    }

    #[cold]
    fn not_literal(&mut self) -> u32 {
        if matches!(self.lx.tok, T::Bad | T::Eof) { return self.unexpected("a string") }
        let (s, e) = (self.lx.start, self.lx.end);
        // `println!(x)` wants to be `println!("{}", x)`.
        let fix = matches!(self.lx.tok, T::Ident | T::SelfValue | T::Int | T::Float).then(|| insert(s, "\"{}\", ", "write a format string before it"));
        let d = diag_fix("format-string", s, e, "the first argument must be a string literal".into(), fix);
        self.stop(d)
    }

    fn print(&mut self, start: u32, op: u8, newline: bool) -> u32 {
        let to = if op == print::ARGS {
            let Some([to]) = self.operands(start, "this macro needs a place to write to") else { return self.err(start, start) };
            if self.lx.tok != T::Comma && !newline { return self.unexpected("`,`") }
            to
        } else { NONE };
        if !newline || self.lx.tok != T::RParen && !self.last_comma() { let id = self.print_from(start, op, newline, ""); return self.write_to(to, id, 5 + 2 * newline as u32) }
        if self.lx.tok != T::RParen { self.lx.next() }
        self.lx.next();
        let s = self.string("\n".into());
        let a = self.extra.len() as u32;
        self.extra.push(PIECE | s);
        let id = self.mk(K::Print, op, start, self.lx.prev_end, [a, 0, 1], Up { flags: 0, depth: 0 });
        self.write_to(to, id, 5 + 2 * newline as u32)
    }

    /// `to.write_fmt(..)`, as which the name of the macro is read.
    fn write_to(&mut self, to: u32, what: u32, len: u32) -> u32 {
        if to == NONE || self.nodes[what as usize].kind != K::Print { return what }
        let start = self.nodes[what as usize].start;
        let base = self.tmp.len();
        self.tmp.push(what);
        let mut up = self.up(ASG, &[to]);
        let (args, n) = self.named([0, 0, start, start + len, 0], base, &mut up);
        self.mk(K::Method, 0, start, self.lx.prev_end, [to, args, n], up)
    }

    /// A format string and its arguments, from the token before them to the `)` after them. `before` comes before its text.
    fn print_from(&mut self, start: u32, op: u8, newline: bool, before: &str) -> u32 {
        // `tmp` holds the pieces, `PIECE | string` or an index into `holes`, then the arguments.
        let (base, first) = (self.tmp.len(), self.holes.len());
        self.lx.next();
        if self.lx.tok != T::Str || self.lx.src[self.lx.start as usize] == b'b' { return self.not_literal() }
        let (fs, fe) = (self.lx.start, self.lx.end);
        self.in_text(fs, fe);
        let errors = self.diags.len();
        if !before.is_empty() { let s = self.string(before.into()); self.tmp.push(PIECE | s) }
        self.format(fs, fe);
        let bad = self.diags.len() > errors;
        if newline {
            match self.tmp[base..].last() {
                Some(&p) if p & PIECE != 0 => self.strs[(p & !PIECE) as usize].push('\n'),
                _ => { let s = self.string("\n".into()); self.tmp.push(PIECE | s) }
            }
        }
        let args = self.tmp.len();
        self.lx.next();
        self.ends();
        if self.lx.tok == T::Comma {
            // Reads the arguments as if the comma were the opening parenthesis.
            self.args();
        } else {
            self.expect(T::RParen, "`,` or `)`");
        }
        if self.fatal { self.tmp.truncate(base); self.holes.truncate(first); return self.err(start, start) }
        self.printed(start, op, bad, [base, args, first])
    }
    /// All of a format string and its arguments have been read: `tmp` has the pieces from `base` on and the arguments
    /// from `args` on, and `holes` those of this one from `first` on. Apart, because arguments may be macros again.
    #[inline(never)]
    fn printed(&mut self, start: u32, op: u8, mut bad: bool, [base, args, first]: [usize; 3]) -> u32 {
        let end = self.lx.prev_end;
        let mut up = Up { flags: if op == print::PANIC { CF } else { 0 }, depth: 0 };
        let (mut names, given) = (vec![], self.tmp.len() - args);
        for i in args..self.tmp.len() {
            let n = self.nodes[self.tmp[i] as usize];
            let target = if n.kind == K::Assign && n.flags & PAREN == 0 { self.nodes[n.a as usize] } else { n };
            if n.kind == K::Assign && target.kind == K::Path && n.flags & PAREN == 0 {
                // `name = value` is no assignment here.
                for id in [n.a, self.tmp[i]] { self.nodes[id as usize].kind = K::Unit }
                let known = names.iter().any(|(a, b, _): &(u32, u32, u32)| self.src(*a, *b) == self.src(target.start, target.end));
                if known { self.soft("duplicate-name", target.start, target.end, format!("the argument `{}` is given twice", text_of(self.src(target.start, target.end))), None); bad = true }
                names.push((target.start, target.end, (i - args) as u32));
                self.tmp[i] = n.b;
            } else if !names.is_empty() && !bad {
                self.soft("format-arguments", n.start, n.end, "arguments without a name must stand before those with one".into(), None);
                bad = true;
            }
            self.join(&mut up, self.tmp[i]);
        }
        let pieces: Vec<u32> = self.tmp[base..args].to_vec();
        let holes: Vec<Hole> = self.holes.drain(first..).collect();
        if !bad && let Err(m) = check_holes(&holes, given, &names, self) {
            self.soft("format-arguments", start, end, m, None);
            bad = true;
        }
        if bad {
            self.tmp.truncate(base);
            return self.err(start, end);
        }
        if pieces.len() + self.tmp.len() - args + holes.len() >= 1 << SPEC || self.specs.len() + holes.len() >= 1 << (31 - SPEC) { return self.stop_unsupported("this is too long for one print") }
        let a = self.extra.len() as u32;
        self.extra.extend_from_slice(&self.tmp[args..]);
        self.tmp.truncate(base);
        // Variables that are named in the text come after the arguments.
        let mut next = 0;
        let mut index = |p: &mut Self, of: Of| match of {
            Of::Nothing => 0,
            Of::Next => { next += 1; next }
            Of::At(i) => i + 1,
            Of::Name(s, e) => {
                if let Some(n) = names.iter().find(|n| p.src(n.0, n.1) == p.src(s, e)) { return n.2 + 1 }
                let hash = lex::hash(p.src(s, e));
                let id = p.mk(K::Path, 0, s, e, [s, e, hash], Up { flags: 0, depth: 0 });
                p.extra.push(id);
                p.extra.len() as u32 - a
            }
        };
        let mut list = Vec::with_capacity(pieces.len());
        for p in &pieces {
            if p & PIECE != 0 { list.push(*p); continue }
            let h = holes[*p as usize - first];
            // The digits of `{:.*}` come before the value.
            let exact = index(self, h.exact);
            let of = index(self, h.of);
            let wide = index(self, h.wide);
            let spec = self.spec_index(Spec { wide, exact, ..h.spec });
            list.push(of - 1 | spec << SPEC);
        }
        let n = self.extra.len() as u32 - a;
        self.extra.extend(&list);
        self.mk(K::Print, op, start, end, [a, n, list.len() as u32], up)
    }

    /// Where the text of a string literal is, and whether escapes mean nothing in it.
    fn inside(&self, start: u32, end: u32) -> (u32, u32, bool) {
        let raw = self.lx.src[start as usize] == b'r';
        let hashes = if raw { lex::raw_hashes(self.lx.src, start as usize + 1).unwrap_or(0) as u32 } else { 0 };
        (start + raw as u32 + hashes + 1, end - 1 - hashes, raw)
    }

    /// The text of a string literal that is a value.
    fn unquote(&mut self, start: u32, end: u32) -> String {
        let (from, to, raw) = self.inside(start, end);
        let src = self.raw(from, to);
        let mut out = String::with_capacity(src.len());
        let (mut at, mut run, mut non_ascii) = (0, 0, 0);
        while at < src.len() {
            non_ascii |= src[at];
            if !(src[at] == b'\\' && !raw || src[at] == b'\r' || src[at] == 0) { at += 1; continue }
            out.push_str(std::str::from_utf8(&src[run..at]).unwrap_or(""));
            at = self.special(from, to, at, false, &mut out);
            run = at;
        }
        out.push_str(std::str::from_utf8(&src[run..]).unwrap_or(""));
        self.no_bidi(non_ascii, start, end);
        out
    }
    /// The bytes of `b"..."`.
    fn byte_string(&mut self, start: u32, end: u32) -> Vec<u8> {
        let (from, to, raw) = self.inside(start + 1, end);
        let (src, mut out, mut at) = (self.raw(from, to), vec![], 0);
        while at < src.len() {
            let c = src[at];
            let place = (from + at as u32, from + at as u32 + 1);
            match c {
                b'\\' if !raw => match byte_escape(&src[at..]) {
                    Ok((b, n)) => { out.extend(b); at += n; continue }
                    Err(n) => {
                        let n = n.min(src.len() - at);
                        self.soft("bad-escape", place.0, place.0 + n as u32, "unknown or malformed escape for a byte".into(), None);
                        at += n;
                        continue;
                    }
                },
                b'\r' if src.get(at + 1) == Some(&b'\n') => {}
                b'\r' => self.soft("syntax", place.0, place.1, "bare carriage return in a string; write `\\r`".into(), None),
                0x80.. => {
                    let n = src[at + 1..].iter().take_while(|c| **c & 0xC0 == 0x80).count();
                    self.soft("bad-character", place.0, place.1 + n as u32, "a byte string has only ASCII characters; write others as `\\x..`".into(), None);
                    at += n;
                }
                _ => out.push(c),
            }
            at += 1;
        }
        out
    }
    fn no_bidi(&mut self, non_ascii: u8, start: u32, end: u32) {
        if non_ascii >= 0x80 && lex::has_bidi(self.src(start, end)) {
            self.soft("bidi-character", start, end, "string contains a character that changes text direction".into(), None);
        }
    }
    /// An escape, `\r` or NUL at `at` in the string whose text is `from..to`. Returns where it ends.
    fn special(&mut self, from: u32, to: u32, at: usize, format: bool, out: &mut String) -> usize {
        let s = self.raw(from, to);
        let off = |i: usize| from + i as u32;
        match s[at] {
            b'\\' => match unescape(&s[at..]) {
                Ok((c, n)) => {
                    let bad = match c {
                        Some('{' | '}') if format => "write braces as `{{` and `}}`, not as escapes",
                        _ => "",
                    };
                    if !bad.is_empty() { self.soft("unsupported", off(at), off(at + n), bad.into(), None) }
                    out.extend(c);
                    at + n
                }
                Err(n) => {
                    let mut e = off(at + n).min(to);
                    while e < to && self.lx.src[e as usize] & 0xC0 == 0x80 { e += 1 }
                    self.soft("bad-escape", off(at), e, "unknown or malformed escape".into(), None);
                    (e - from) as usize
                }
            },
            b'\r' if s.get(at + 1) == Some(&b'\n') => at + 1,
            c => {
                let m = if c == 0 { "a NUL character in a string is not supported; write `\\0`" } else { "bare carriage return in a string; write `\\r`" };
                self.soft("syntax", off(at), off(at + 1), m.into(), None);
                at + 1
            }
        }
    }

    /// The number of a character literal, or of a byte literal without its `b`.
    fn character(&mut self, start: u32, end: u32, byte: bool) -> Option<u32> {
        let s = self.raw(start + 1, end - 1);
        let mut bad = |m: &str| { self.soft("bad-escape", start, end, m.into(), None); None };
        if s[0] == b'\\' {
            if let (true, [_, b'x', h, l]) = (byte, s) {
                let digit = |c: u8| (c as char).to_digit(16);
                return match (digit(*h), digit(*l)) { (Some(h), Some(l)) => Some(h * 16 + l), _ => bad("unknown or malformed escape") };
            }
            return match unescape(s) {
                Ok((Some(_), _)) if byte && s[1] == b'u' => bad("a byte literal cannot have a unicode escape"),
                Ok((Some(c), n)) if n == s.len() => Some(c as u32),
                _ => bad("unknown or malformed escape"),
            };
        }
        let c = std::str::from_utf8(s).ok().and_then(|s| s.chars().next())?;
        if matches!(c, '\n' | '\r' | '\t') { return bad("write this character as an escape, such as `\\n` or `\\t`") }
        if byte && !c.is_ascii() { return bad("a byte literal must be an ASCII character") }
        Some(c as u32)
    }

    /// Split a format string literal into pieces on `tmp`: `PIECE | string`, or
    /// an index into `holes`.
    fn format(&mut self, start: u32, end: u32) {
        let (from, to, raw) = self.inside(start, end);
        let s = self.raw(from, to);
        let off = |i: usize| from + i as u32;
        // Runs of plain text are copied whole.
        let mut out = String::new();
        let mut i = 0;
        let mut run = 0;
        let mut non_ascii = 0;
        let text = |a: usize, b: usize| std::str::from_utf8(&s[a..b]).unwrap_or("");
        while i < s.len() {
            let c = s[i];
            non_ascii |= c;
            if !matches!(c, b'{' | b'}' | b'\r' | 0) && (c != b'\\' || raw) { i += 1; continue }
            out.push_str(text(run, i));
            match c {
                b'{' if s.get(i + 1) == Some(&b'{') => { out.push('{'); i += 2 }
                b'}' if s.get(i + 1) == Some(&b'}') => { out.push('}'); i += 2 }
                b'}' => {
                    let fix = insert(off(i), "}", "write `}}` for a literal brace");
                    self.soft("format-string", off(i), off(i + 1), "unmatched `}` in format string".into(), Some(fix));
                    i += 1;
                }
                b'{' => {
                    // A `}` may be what fills the space.
                    let fill = s[i..].iter().position(|&c| c == b':').filter(|&n| s[i + n + 1..].starts_with(b"}") && matches!(s.get(i + n + 2), Some(b'<' | b'^' | b'>')));
                    let from = fill.map_or(i, |n| i + n + 2);
                    let Some(len) = s[from..].iter().position(|&c| c == b'}').map(|n| n + from - i) else {
                        self.soft("format-string", off(i), off(i + 1), "unmatched `{` in format string".into(), None);
                        i += 1;
                        run = i;
                        continue;
                    };
                    let inner = &s[i + 1..i + len];
                    if !out.is_empty() { let k = self.string(std::mem::take(&mut out)); self.tmp.push(PIECE | k) }
                    let (name, spec) = match inner.iter().position(|&c| c == b':') {
                        Some(n) => (&inner[..n], spec(text_of(&inner[n + 1..]), off(i + n + 2))),
                        None => (inner.trim_ascii_end(), Ok(Hole { of: Of::Next, spec: Spec::default(), wide: Of::Nothing, exact: Of::Nothing })),
                    };
                    match (spec, reference(text_of(name), off(i + 1))) {
                        (Ok(h), Some(of)) => {
                            self.tmp.push(self.holes.len() as u32);
                            self.holes.push(Hole { of, ..h });
                        }
                        (Err(m), Some(_)) => self.soft("unsupported", off(i), off(i + len + 1), m.into(), None),
                        _ => self.soft("unsupported", off(i), off(i + len + 1), "only a name, a number or nothing can stand here before the `:`; put other values after the text".into(), None),
                    }
                    i += len + 1;
                }
                _ => i = self.special(from, to, i, true, &mut out),
            }
            run = i;
        }
        out.push_str(text(run, s.len()));
        if !out.is_empty() { let k = self.string(out); self.tmp.push(PIECE | k) }
        self.no_bidi(non_ascii, start, end);
    }

    fn spec_index(&mut self, f: Spec) -> u32 {
        if self.specs.is_empty() { self.specs.push(Spec::default()) }
        let i = self.specs.iter().position(|s| *s == f).unwrap_or_else(|| { self.specs.push(f); self.specs.len() - 1 });
        i as u32
    }
}

/// What stands in braces before a `:`, or before a `$`: a name, a number, or nothing. `at` is where.
fn reference(s: &str, at: u32) -> Option<Of> {
    if s.is_empty() { return Some(Of::Next) }
    if s.bytes().all(|c| c.is_ascii_digit()) { return s.parse().ok().filter(|n| *n < 1 << (SPEC - 1)).map(Of::At) }
    let ident = !s.as_bytes()[0].is_ascii_digit() && s.bytes().all(lex::is_ident) && s != "_";
    ident.then(|| Of::Name(at, at + s.len() as u32))
}
/// Is there a value for everything in the text, and a use for every value?
fn check_holes(holes: &[Hole], given: usize, names: &[(u32, u32, u32)], p: &Parser) -> Result<(), String> {
    let all = || holes.iter().flat_map(|h| [h.exact, h.of, h.wide]);
    // `{}` can mean those with a name too.
    let count = all().filter(|r| *r == Of::Next).count();
    if names.is_empty() && !all().any(|r| matches!(r, Of::At(_))) {
        if count == given { return Ok(()) }
        return Err(format!("the text has {count} `{{}}`, but {given} arguments were given"));
    }
    if let Some(i) = all().find_map(|r| match r { Of::At(i) if i as usize >= given => Some(i), _ => None }) { return Err(format!("there is no argument number {i}; the first is 0, and there are {given}")) }
    if count > given { return Err(format!("the text has {count} `{{}}`, but {given} arguments were given")) }
    let is_used = |i: usize| i < count || all().any(|r| match r { Of::At(k) => k as usize == i, Of::Name(s, e) => names.iter().any(|n| n.2 as usize == i && p.src(n.0, n.1) == p.src(s, e)), _ => false });
    match (0..given).find(|i| !is_used(*i)) { Some(i) => Err(format!("the text never uses argument number {i}; the first is 0")), None => Ok(()) }
}

fn text_of(s: &[u8]) -> &str { std::str::from_utf8(s).unwrap_or("") }

/// The format after a `:` in braces, or why there is none. It stands `at` this place.
fn spec(s: &str, at: u32) -> Result<Hole, &'static str> {
    let mut f = Spec::default();
    let mut h = Hole { of: Of::Next, spec: f, wide: Of::Nothing, exact: Of::Nothing };
    // `wide$` and `.exact$` are taken out.
    let mut short = s.to_string();
    while let Some(end) = short.find('$') {
        let from = short[..end].rfind(|c: char| !c.is_ascii() || !lex::is_ident(c as u8)).map_or(0, |i| i + short[i..].chars().next().map_or(1, char::len_utf8));
        // The flag `0` may stand before a name or number, and a letter that fills before the side.
        let from = if from + 1 < end && short.as_bytes()[from] == b'0' { from + 1 } else { from };
        let Some(of @ (Of::At(_) | Of::Name(..))) = reference(&short[from..end], at + from as u32 + (s.len() - short.len()) as u32) else { return Err("a name or number must stand before the `$` in a format") };
        if from > 0 && short.as_bytes()[from - 1] == b'.' { h.exact = of; short.replace_range(from - 1..=end, "") } else { h.wide = of; short.replace_range(from..=end, "") }
    }
    if let Some(i) = short.find(".*") { h.exact = Of::Next; short.replace_range(i..i + 2, "") }
    let s = &*short;
    let mut it = s.chars().peekable();
    let align = |c: char| matches!(c, '<' | '^' | '>');
    let second = s.chars().nth(1);
    if second.is_some_and(align) { f.fill = it.next(); }
    if let Some(c) = it.next_if(|c| align(*c)) { f.align = c as u8 }
    if it.next_if_eq(&'-').is_some() { return Err("the sign `-` in a format has no meaning; leave it out") }
    f.plus = it.next_if_eq(&'+').is_some();
    f.alternate = it.next_if_eq(&'#').is_some();
    // A `0` before the width, not the width itself: Rust reads `{:0}` as the flag too.
    f.zero = it.next_if_eq(&'0').is_some();
    let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = None;
        while let Some(d) = it.peek().and_then(|c| c.to_digit(10)) { n = Some((n.unwrap_or(0u32) * 10 + d).min(1 << 20)); it.next(); }
        n
    };
    f.width = number(&mut it).unwrap_or(0);
    if it.next_if_eq(&'.').is_some() {
        f.digits = Some(number(&mut it).ok_or("a number of digits must follow the `.` in a format")?);
    }
    if f.width > 0xFFFF || f.digits.is_some_and(|d| d > 0xFFFF) { return Err("Rust allows no more than 65535 here") }
    match (it.next(), it.next()) {
        (None, _) => {}
        (Some('?'), None) => f.debug = true,
        (Some(c @ ('x' | 'X' | 'o' | 'b' | 'e' | 'E')), None) => f.radix = c as u8,
        (Some(c @ ('x' | 'X')), Some('?')) if it.next().is_none() => (f.radix, f.debug) = (c as u8, true),
        _ => return Err("this format is not known; there are `{}`, `{:?}`, `{:#?}`, `{:>8}`, `{:08.3}`, `{:#x}`, `{:>width$}` and their combinations"),
    }
    h.spec = f;
    Ok(h)
}

/// Decode the escape at the start of `s`: the character (none for a line
/// continuation) and its length, or Err(length of the bad escape).
/// The text of the literal that stands there.
pub fn unquoted(src: &[u8], (start, end): (u32, u32)) -> Result<String, Vec<Diag>> {
    let mut p = Parser::new(text_of(src), None);
    let s = p.unquote(start, end);
    if p.diags.is_empty() { Ok(s) } else { Err(p.diags) }
}

/// What rustc says of the literal `lx` is at as soon as it reads the file, even where nothing uses it. It asks for a suffix
/// that means something, or a value that fits, only of those that are used.
pub(crate) fn unreadable(lx: &Lexer) -> Option<Diag> {
    let (start, end) = (lx.start, lx.end);
    let s = &lx.src[start as usize..end as usize];
    match lx.tok {
        T::Int | T::Float => lex::bad_number(s, &lx.src[end as usize..]).map(|m| diag("bad-literal", start, end, m.into())),
        T::Str | T::Char => {
            let char = lx.tok == T::Char;
            // Nearly all have nothing to look at.
            if s.iter().all(|&c| c != b'\\' && c != b'\r' && c < 0x80 && !(char && matches!(c, b'\n' | b'\t'))) { return None }
            if lex::has_bidi(s) { return Some(diag("bidi-character", start, end, "string contains a character that changes text direction".into())) }
            let byte = s[0] == b'b';
            let (mut p, n) = (Parser::new(text_of(s), None), end - start);
            if char { p.character(byte as u32, n, byte); } else if byte { p.byte_string(0, n); } else { p.unquote(0, n); }
            // rustc has nothing against a NUL.
            p.diags.into_iter().find(|d| s.get(d.start as usize) != Some(&0)).map(|d| Diag { start: start + d.start, end: start + d.end, ..d })
        }
        _ => None,
    }
}

pub(super) fn unescape(s: &[u8]) -> Result<(Option<char>, usize), usize> {
    let c = match s.get(1).ok_or(1usize)? {
        b'n' => '\n', b't' => '\t', b'r' => '\r', b'0' => '\0', b'\\' => '\\', b'"' => '"', b'\'' => '\'',
        b'x' => {
            let hex = s.get(2..4).filter(|h| h.iter().all(|c| c.is_ascii_hexdigit())).ok_or(2usize)?;
            let v = hex.iter().fold(0, |v, &c| v * 16 + (c as char).to_digit(16).unwrap_or(0));
            return if v < 0x80 { Ok((char::from_u32(v), 4)) } else { Err(4) };
        }
        b'u' => {
            let len = s.iter().position(|&c| c == b'}').ok_or(2usize)?;
            if s.get(2) != Some(&b'{') || s.get(3) == Some(&b'_') { return Err(2) }
            let (mut v, mut digits) = (0u32, 0);
            for &c in &s[3..len] {
                if c == b'_' { continue }
                v = v.wrapping_mul(16) + (c as char).to_digit(16).ok_or(2usize)?;
                digits += 1;
            }
            if !(1..=6).contains(&digits) { return Err(len + 1) }
            return char::from_u32(v).map(|c| (Some(c), len + 1)).ok_or(len + 1);
        }
        b'\n' | b'\r' if s[1] == b'\n' || s.get(2) == Some(&b'\n') => {
            let n = s[1..].iter().take_while(|c| matches!(c, b' ' | b'\n' | b'\t' | b'\r')).count();
            return Ok((None, n + 1));
        }
        _ => return Err(2),
    };
    Ok((Some(c), 2))
}

/// The same in `b"..."`.
fn byte_escape(s: &[u8]) -> Result<(Option<u8>, usize), usize> {
    match s.get(1) {
        Some(b'x') => {
            let hex = s.get(2..4).filter(|h| h.iter().all(|c| c.is_ascii_hexdigit())).ok_or(2usize)?;
            Ok((Some(hex.iter().fold(0, |v, &c| v << 4 | (c as char).to_digit(16).unwrap_or(0) as u8)), 4))
        }
        Some(b'u') => Err(2),
        _ => unescape(s).map(|(c, n)| (c.map(|c| c as u8), n)),
    }
}

/// The text of an expression with rustc's spacing, for assertion messages.
pub(crate) fn stringify(src: &[u8]) -> String {
    let Ok(src) = std::str::from_utf8(src) else { return String::new() };
    let mut lx = Lexer::new(src, false);
    let mut out = String::with_capacity(src.len() + 8);
    lx.next();
    // What came before: nothing yet or an operator (so `-` is unary), a unary
    // operator, or a value.
    #[derive(PartialEq, Clone, Copy)]
    enum P { Op, Unary, Open, Name, Value, Brace }
    let mut prev = P::Open;
    // In the `|..|` of a closure, and how many `<` of a type are open.
    let (mut params, mut angles) = (false, 0);
    while !matches!(lx.tok, T::Eof | T::Bad) {
        let t = lx.tok;
        let s = &src[lx.start as usize..lx.end as usize];
        lx.next();
        if t == T::Comma && lx.tok == T::RParen { continue }
        // The arguments of a macro stay as they were written.
        if t == T::Not && prev == P::Name && matches!(lx.tok, T::LParen | T::LBracket | T::LBrace) {
            let (from, brace, mut depth) = (lx.end as usize, lx.tok == T::LBrace, 1);
            while depth > 0 {
                lx.next();
                match lx.tok { T::LParen | T::LBracket | T::LBrace => depth += 1, T::RParen | T::RBracket | T::RBrace => depth -= 1, T::Eof | T::Bad => break, _ => {} }
            }
            let inside = crate::macros::spaced(&src[from..lx.start as usize]);
            out.push('!');
            if brace { out.push(' ') }
            out.push_str(&src[from - 1..from]);
            if brace { out.push(' ') }
            out.push_str(&inside);
            if brace { out.push(' ') }
            out.push_str(&src[lx.start as usize..lx.end as usize]);
            prev = P::Value;
            lx.next();
            continue;
        }
        let operand = !matches!(prev, P::Name | P::Value);
        // `|x|`, `::<i32>` and `<T as A>`
        let opens = !params && angles == 0 && t == T::Or && operand || t == T::Lt && (angles > 0 || operand);
        let closes = !opens && params && angles == 0 && t == T::Or || angles > 0 && matches!(t, T::Gt | T::Shr);
        if t == T::Or { params = opens }
        if t == T::Lt && opens { angles += 1 } else if closes && t != T::Or { angles -= 1 + (t == T::Shr) as i32 }
        if opens || closes {
            if opens && !(t == T::Lt && angles > 1 || matches!(prev, P::Open | P::Unary)) { out.push(' ') }
            out.push_str(s);
            prev = if opens { P::Open } else if t == T::Or { P::Op } else { P::Name };
            continue;
        }
        let now = match t {
            T::LParen | T::LBracket => P::Open,
            T::Dot | T::PathSep => P::Unary,
            T::Minus | T::Not | T::And | T::Star if !matches!(prev, P::Name | P::Value) => P::Unary,
            T::Ident | T::SelfValue | T::SelfType => P::Name,
            T::Int | T::Float | T::Str | T::Char | T::True | T::False | T::RParen | T::RBracket => P::Value,
            T::LBrace | T::RBrace => P::Brace,
            _ => P::Op,
        };
        let tight = matches!(prev, P::Open | P::Unary)
            || matches!(t, T::RParen | T::RBracket | T::Comma | T::Semi | T::Dot | T::Colon | T::PathSep)
            || matches!(t, T::LParen | T::LBracket) && matches!(prev, P::Name | P::Value)
            || t == T::RBrace && out.ends_with('{');
        if !tight { out.push(' ') }
        out.push_str(s);
        prev = now;
    }
    out
}

/// Where the fragment ends that begins at `start`: where the next token begins. Calls in the text are
/// groups. An error, perhaps with its message, if this is none or none that is known here. Without a `kind` it is an item.
pub(crate) fn fragment(text: &str, start: u32, kind: Option<marks::Group>, choice: bool) -> Result<u32, Option<String>> {
    use marks::Group;
    let mut p = Parser::new("", None);
    p.lx = Lexer::new(text, false);
    p.lx.pos = start as usize;
    p.lx.next();
    p.made.checking = true;
    match kind {
        None => p.an_item(),
        Some(Group::Type) => { p.a_type(true); }
        Some(Group::Path) => { p.a_path(); }
        Some(Group::Pattern) => { p.pattern(choice); }
        Some(Group::Block) => { p.block(false); }
        Some(Group::Statement) => p.one_statement(),
        _ => { let e = p.expr(0); p.only_conditions(e, false); }
    }
    if let Some(d) = p.diags.iter().find(|d| !strip::later(d)) { return Err(Some(d.message.clone())) }
    // To rustc, these would still belong to it, or begin with a `<` that does. Then this must not look like a rule that does not fit.
    let tok = p.lx.tok;
    let mut before = &text.as_bytes()[..p.lx.prev_end as usize];
    while let Some((c, rest)) = before.split_last() && (marks::is_mark(*c) || *c == b' ') { before = rest }
    let value = matches!(kind, Some(Group::Expr | Group::Literal)) || kind == Some(Group::Statement) && !matches!(before.last(), Some(b'}' | b';'));
    // A `{` belongs to a name before it, but not to a number or a field.
    let from = before.len() - before.iter().rev().take_while(|c| lex::is_ident(**c)).count();
    let field = before[..from].trim_ascii_end();
    let named = match before.get(from) { Some(c) => !c.is_ascii_digit() && (!field.ends_with(b".") || field.ends_with(b"..")), None => before.last() == Some(&b'>') };
    // The parser of types leaves `+` to others.
    let more = matches!(tok, T::LArrow | T::Le | T::ShlEq) || value && (matches!(tok, T::Dot | T::DotDot | T::Question | T::LParen | T::LBracket | T::As | T::Eq | T::AndAnd | T::OrOr | T::PathSep) || (T::Plus..=T::ShrEq).contains(&tok) || tok == T::LBrace && named) || kind == Some(Group::Type) && p.lx.tok == T::Plus || kind == Some(Group::Pattern) && (p.lx.tok == T::DotDot || matches!(crate::parse::text(&p.lx), b"..=" | b"..."));
    if p.fatal || p.lx.tok == T::Bad || more { return Err(None) }
    // The `;` after a `let` is not of the fragment.
    if kind == Some(Group::Statement) && p.lx.prev_end > start + 1 && text.as_bytes()[p.lx.prev_end as usize - 1] == b';' { return Ok(p.lx.prev_end - 1) }
    Ok(p.lx.start)
}
