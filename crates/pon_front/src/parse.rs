//! Tokens to a syntax tree held in flat arenas.
use crate::item::{self, check_binding, prim, skip_group, text, unexpected};
use crate::lex::{self, Lexer, T};
use crate::scan::insert;
use crate::{Prim, Type, diag, diag_fix};
use pon_ir::{Diag, Fix};

mod pattern;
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
    Unit,
    /// Value in `a` (low) and `b` (high); `op` is the suffix type or `NO_TY`.
    Lit,
    /// Bits in `a` and `b`; `op` as for Lit.
    Float,
    /// Value in `a`.
    Bool,
    /// Value in `a`.
    Char,
    /// `strs[a]`
    Str,
    /// Bits of a named constant in `a` and `b`. Only the checker makes these.
    Const,
    /// Name at `a..b` with hash `c`. The checker sets `c` to the declaration,
    /// and `op` to `PASS` flags for an argument that is itself a reference.
    Path,
    /// `Type::NAME`; `a` is a `Name` in `extra`.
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
    /// `a as op`.
    Cast,
    /// `extra[b..b+c]` are the arguments, and a `Name` stands before them.
    /// The checker sets `a` to the SymId. With `op` BIG_TY it is a `Some::<T>(x)` or the like, and
    /// after the arguments comes the index of its type in `types`.
    Call,
    /// `a.name(..)`, otherwise like Call. The checker sets `op` to a `method`
    /// number and `extra[b-1]` to the SymId. Of the `Name`, the first two words are the type
    /// written in `name::<..>`: 1 + what `op` is for Let, and an index into `types`.
    Method,
    /// `Name { field: value, .. }`: `a` is a `Name` in `extra`, followed by `b` times
    /// the field's start, end and hash, and the value. The checker replaces the
    /// hash by the field's number, and sets `c` to that of the variant, if it is one.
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
    /// Value or NONE.
    Break,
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
    /// `std::process::exit(a)`. Only the checker makes these.
    Exit,
    /// An operation on memory, for the library only: `op` is an index into
    /// `library::RAW`, and `extra[b..b+c]` are the arguments.
    Raw,
}

/// Words in `extra` that make up a name: start and end of what stands before
/// the last `::` (both 0 if nothing does), then start, end and hash of the rest.
pub const NAME: usize = 5;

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

/// What `Node::op` means for a For, Range or Part.
pub mod range { pub const OPEN: u8 = 0; pub const CLOSED: u8 = 1; pub const OTHER: u8 = 2; }
/// What it means for a Print: where the text goes.
pub mod print { pub const STDOUT: u8 = 0; pub const STDERR: u8 = 1; pub const STRING: u8 = 2; pub const PANIC: u8 = 3; }
/// What it means for a Make.
pub mod make { pub const NEW: u8 = 0; pub const CAPACITY: u8 = 1; pub const TEXT: u8 = 2; pub const ARRAY: u8 = 3; }
/// For Array and Repeat.
pub const VEC: u8 = 1;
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
    /// b'x', b'X', b'o', b'b', or 0.
    pub radix: u8,
    /// b'<', b'^', b'>', or 0 for what suits the type.
    pub align: u8,
    pub fill: Option<char>,
    pub width: u32,
    pub digits: Option<u32>,
}
impl Spec {
    pub fn is_plain(&self) -> bool { *self == Spec::default() }
}
pub const NO_TY: u8 = 0xFF;
pub const ERR_TY: u8 = 0xFE;
/// The written type is in `Parser::types`.
pub const BIG_TY: u8 = 0xFD;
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

// ------------------------------------------------ Bodies

pub struct Parser<'a> {
    pub lx: Lexer<'a>,
    pub nodes: Vec<Node>,
    pub extra: Vec<u32>,
    pub strs: Vec<String>,
    /// Written types that are not primitive, and where they stand.
    pub types: Vec<(Type, (u32, u32))>,
    pub pats: Vec<Pat>,
    /// Formats in Print pieces. The first is that of `{}`.
    pub specs: Vec<Spec>,
    /// The type whose `impl` block this stands in.
    pub owner: Option<&'a str>,
    pub diags: Vec<Diag>,
    /// A syntax error ended parsing early.
    pub fatal: bool,
    tmp: Vec<u32>,
    nest: u32,
    /// Directly inside a condition, where `{` starts the body.
    in_cond: bool,
    /// How many `let` conditions there are that are not known to stand in the right place.
    lets: u32,
}

/// Flags and height gathered from a node's children.
#[derive(Clone, Copy)]
struct Up { flags: u8, depth: u8 }

enum Macro { Print(u8, bool), Panic, Assert, AssertCmp(u8), Vec, Matches }

impl<'a> Parser<'a> {
    pub fn new(src: &'a str, owner: Option<&'a str>) -> Self {
        let n = src.len();
        Parser {
            lx: Lexer::new(src, true),
            nodes: Vec::with_capacity(n / 4 + 8),
            extra: Vec::with_capacity(n / 8 + 8),
            strs: Vec::new(), types: Vec::new(), pats: Vec::new(), specs: Vec::new(), owner,
            diags: Vec::new(),
            fatal: false,
            tmp: Vec::with_capacity(16),
            nest: 0,
            in_cond: false,
            lets: 0,
        }
    }

    pub fn src(&self, start: u32, end: u32) -> &'a [u8] { &self.lx.src[start as usize..end as usize] }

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
        if up.depth > MAX_DEPTH {
            return self.too_deep(start);
        }
        let id = self.nodes.len() as u32;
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
        if self.lx.tok != T::LBrace { return self.unexpected("`{`") }
        self.nest += 1;
        if self.nest > MAX_NEST { return self.too_deep(start) }
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        while body && self.lx.tok == T::InnerDoc { self.lx.next() }
        let base = self.tmp.len();
        let mut tail = NONE;
        let mut up = Up { flags: 0, depth: 0 };
        loop {
            match self.lx.tok {
                T::RBrace => break,
                T::Semi => { self.lx.next(); continue }
                T::Eof => {
                    let d = diag("unclosed-brace", start, start + 1, "this `{` is never closed".into());
                    self.stop(d);
                    break;
                }
                _ => {}
            }
            let (id, is_tail) = self.stmt();
            self.join(&mut up, id);
            if is_tail { tail = id; break }
            self.tmp.push(id);
        }
        self.nest -= 1;
        self.in_cond = cond;
        let end = self.lx.end;
        self.lx.next();
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        self.mk(K::Block, 0, start, end, [a, n, tail], up)
    }

    /// One statement, and whether it is the block's final value.
    fn stmt(&mut self) -> (u32, bool) {
        if self.lx.tok != T::OuterDoc { return self.plain_stmt() }
        let (s, e) = (self.lx.start, self.lx.end);
        while self.lx.tok == T::OuterDoc { self.lx.next() }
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
        if !unit || n.flags & PAREN != 0 {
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
            T::Fn => return (self.stop_unsupported("functions inside functions are not supported"), false),
            T::ItemKw | T::Struct | T::Impl | T::Const | T::Pub => return (self.stop_unsupported("items can only be declared at the top level, not inside functions"), false),
            _ => {}
        }
        // A block-like expression that starts a statement ends it, unless `.` follows.
        if matches!(self.lx.tok, T::LBrace | T::If | T::While | T::For | T::Loop | T::Match) {
            let mut e = self.primary();
            if !matches!(self.lx.tok, T::Dot | T::Question) {
                match self.lx.tok {
                    T::RBrace => return (e, true),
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

    /// `{ .. } + 1` at the start of a statement.
    #[cold]
    fn block_as_operand(&mut self, e: u32) -> u32 {
        let n = self.nodes[e as usize];
        let s = String::from_utf8_lossy(self.src(n.start, n.end));
        let fix = Fix { description: "add parentheses".into(), start: n.start, end: n.end, replacement: format!("({s})") };
        let msg = "the statement ended at the `}` before this; to use that value, put it in parentheses".into();
        let d = diag_fix("syntax", self.lx.start, self.lx.end, msg, Some(fix));
        self.stop(d)
    }

    fn end_stmt(&mut self, e: u32) -> (u32, bool) {
        if self.lx.tok == T::RBrace { return (e, true) }
        self.nodes[e as usize].flags |= SEMI;
        self.semi();
        (e, false)
    }

    /// The `;` after a statement; a missing one is reported and assumed when
    /// what follows clearly begins something new.
    fn semi(&mut self) {
        if self.lx.tok == T::Semi { return self.lx.next() }
        if self.fatal { return }
        let at = self.lx.prev_end;
        let new_line = self.lx.lines.last().is_some_and(|&l| l > at);
        let starts = matches!(
            self.lx.tok,
            T::Let | T::If | T::While | T::For | T::Loop | T::Match | T::Return | T::Break | T::Continue | T::RBrace
        ) || new_line && matches!(self.lx.tok, T::Ident | T::SelfValue | T::SelfType | T::Int | T::True | T::False);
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
        let next = self.lx.src[self.lx.pos..].trim_ascii_start();
        let plain = self.lx.tok == T::Ident && matches!(next.first(), Some(b':' | b'=' | b';')) && !next.starts_with(b"::") && text(&self.lx) != b"None";
        // `mut name @ pattern`
        let bound = self.lx.tok == T::Mut && {
            let rest = next.iter().position(|&c| !lex::is_ident(c)).map_or(&[][..], |i| &next[i..]);
            rest.trim_ascii_start().starts_with(b"@")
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
        let n = self.diags.len();
        self.lx.open = generic;
        let t = item::ty(&mut self.lx, &mut self.diags, generic, self.owner, 0, None);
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

    /// An expression made of operators binding at least as tightly as `min`.
    fn expr(&mut self, min: u8) -> u32 {
        self.nest += 1;
        if self.nest > MAX_NEST { return self.too_deep(self.lx.start) }
        let lhs = self.prefix();
        let e = self.climb(lhs, min);
        self.nest -= 1;
        e
    }

    /// Extend `lhs` with binary operators, casts and assignments.
    fn climb(&mut self, mut lhs: u32, min: u8) -> u32 {
        loop {
            let t = self.lx.tok;
            let start = self.nodes[lhs as usize].start;
            let prec = match t {
                T::As => {
                    // `as` binds tighter than every other operator here.
                    self.lx.next();
                    let mut ty = self.ty(false);
                    let end = self.lx.prev_end;
                    if ty == BIG_TY {
                        ty = ERR_TY;
                        if let Some((_, at)) = self.types.pop() {
                            self.soft("bad-cast", at.0, at.1, "`as` only converts to numbers, bool and char".into(), None);
                        }
                    }
                    let up = self.up(0, &[lhs]);
                    lhs = self.mk(K::Cast, ty, start, end, [lhs, 0, 0], up);
                    if matches!(self.lx.tok, T::Lt | T::Shl) && !self.fatal && !self.src(start, end).ends_with(b")") { self.cast_before_less(start, end) }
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
                T::DotDot if min <= 2 => { lhs = self.range(lhs); continue }
                T::LArrow if min <= 5 => {
                    let (s, e) = (self.lx.start, self.lx.end);
                    let fix = Fix { description: "add a space".into(), start: s, end: e, replacement: "< -".into() };
                    let d = diag_fix("syntax", s, e, "Rust reads `<-` as one token; write `< -`".into(), Some(fix));
                    return self.stop(d);
                }
                _ => return lhs,
            };
            if prec < min { return lhs }
            let op_start = self.lx.start;
            if matches!(t, T::Plus | T::Minus) && self.step_operator(lhs, t) {
                lhs = self.err(start, self.lx.prev_end);
                continue;
            }
            self.lx.next();
            if prec == 1 {
                let rhs = self.expr(1);
                let end = self.nodes[rhs as usize].end;
                if t == T::Eq && self.nodes[lhs as usize].kind == K::Tuple { lhs = self.assign_parts(lhs, rhs); continue }
                if !matches!(self.nodes[lhs as usize].kind, K::Path | K::Field | K::Index | K::Deref) {
                    if self.nodes[lhs as usize].kind != K::Err {
                        let e = self.nodes[lhs as usize].end;
                        self.soft("invalid-assignment", start, e, "only a variable, a field or an element can be assigned to".into(), None);
                    }
                    lhs = self.err(start, end);
                    continue;
                }
                let up = self.up(ASG, &[lhs, rhs]);
                let (k, op) = if t == T::Eq { (K::Assign, 0) } else { (K::AssignOp, t as u8 - T::PlusEq as u8) };
                lhs = self.mk(k, op, start, end, [lhs, rhs, 0], up);
                continue;
            }
            let rhs = self.expr(prec + 1);
            let end = self.nodes[rhs as usize].end;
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
                self.mk(K::Bin, t as u8 - T::Plus as u8, start, end, [lhs, rhs, op_start], up)
            };
        }
    }

    #[cold]
    fn cast_before_less(&mut self, start: u32, end: u32) {
        let s = String::from_utf8_lossy(self.src(start, end));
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
    fn prefix(&mut self) -> u32 {
        let start = self.lx.start;
        let t = self.lx.tok;
        match t {
            T::Ident | T::SelfValue | T::Int => { let e = self.primary(); self.postfix(e) }
            T::Minus | T::Not | T::And | T::AndAnd | T::Star => {
                self.nest += 1;
                if self.nest > MAX_NEST { return self.too_deep(start) }
                let op_end = self.lx.end;
                self.lx.next();
                let mutable = t == T::And && self.lx.tok == T::Mut;
                if mutable { self.lx.next() }
                let e = self.prefix();
                self.nest -= 1;
                let end = self.nodes[e as usize].end;
                if t == T::AndAnd {
                    self.soft("unsupported", start, op_end, "references to references are not supported".into(), None);
                    return self.err(start, end);
                }
                if t == T::Minus && self.nodes[e as usize].kind == K::Lit { self.nodes[e as usize].flags |= NEGLIT }
                let up = self.up(if mutable { ASG } else { 0 }, &[e]);
                let kind = match t { T::Minus => K::Neg, T::Not => K::Not, T::Star => K::Deref, _ => K::Ref };
                self.mk(kind, mutable as u8, start, end, [e, 0, 0], up)
            }
            T::Return | T::Break => {
                self.lx.next();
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
                self.mk(if t == T::Return { K::Return } else { K::Break }, 0, start, end, [value, 0, 0], up)
            }
            T::Continue => {
                self.lx.next();
                if self.lx.tok == T::Lifetime { return self.stop_unsupported("loop labels are not supported") }
                if self.lx.tok == T::As { return self.unexpected("`;`") }
                self.mk(K::Continue, 0, start, self.lx.prev_end, [0; 3], Up { flags: CF | JUMP, depth: 0 })
            }
            T::Or | T::OrOr => self.stop_unsupported("closures are not supported"),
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
        let start = if from == NONE { self.lx.start } else { self.nodes[from as usize].start };
        let op = match text(&self.lx) { b".." => range::OPEN, b"..=" => range::CLOSED, _ => return self.unexpected("`..` or `..=`") };
        self.lx.next();
        let open = matches!(self.lx.tok, T::RBracket | T::RParen | T::Comma | T::Semi | T::RBrace | T::Eof) || self.in_cond && self.lx.tok == T::LBrace;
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
            T::Ident | T::SelfValue | T::SelfType | T::Const | T::Underscore | T::Int | T::Float | T::Str | T::Char | T::Lifetime | T::Bad | T::Break
                | T::Continue | T::Return | T::False | T::True | T::For | T::If | T::Loop | T::Match | T::While
                | T::OtherKw | T::LParen | T::LBrace | T::LBracket | T::DotDot | T::PathSep | T::Not | T::AndAnd
                | T::OrOr | T::Minus | T::Star | T::And | T::Or | T::Lt | T::Shl | T::LArrow | T::Hash
        )
    }

    /// Fields, method calls and indexing.
    fn postfix(&mut self, mut e: u32) -> u32 {
        loop {
            let start = self.nodes[e as usize].start;
            match self.lx.tok {
                T::Dot => {
                    self.lx.next();
                    let (s, end, hash) = (self.lx.start, self.lx.end, self.lx.hash);
                    match self.lx.tok {
                        T::Ident => {}
                        T::Int | T::Float => { e = self.parts(e, start); continue }
                        _ => return self.unexpected("a field or method name"),
                    }
                    self.lx.next();
                    let mut written = [0; 2];
                    if self.lx.tok == T::PathSep {
                        if self.src(s, end) != b"parse" { return self.stop_unsupported("generic arguments are only supported for `parse`") }
                        self.lx.next();
                        written = self.angles();
                        if self.lx.tok != T::LParen { return self.unexpected("`(`") }
                    }
                    if self.lx.tok != T::LParen {
                        let up = self.up(0, &[e]);
                        e = self.mk(K::Field, 0, start, end, [e, s, end], up);
                        continue;
                    }
                    let base = self.args();
                    // The method may change its receiver.
                    let mut up = self.up(ASG, &[e]);
                    let (args, n) = self.named([written[0], written[1], s, end, hash], base, &mut up);
                    e = self.mk(K::Method, 0, start, self.lx.prev_end, [e, args, n], up);
                }
                T::Question => {
                    self.lx.next();
                    let up = self.up(CF | JUMP, &[e]);
                    e = self.mk(K::Try, 0, start, self.lx.prev_end, [e, 0, 0], up);
                }
                T::LParen => {
                    if self.nodes[e as usize].kind == K::Err {
                        // Already reported.
                        let base = self.args();
                        self.tmp.truncate(base);
                        e = self.err(start, self.lx.prev_end);
                        continue;
                    }
                    return self.stop_unsupported("only functions can be called, by name");
                }
                T::LBracket => {
                    let cond = std::mem::replace(&mut self.in_cond, false);
                    self.lx.next();
                    let i = self.expr(0);
                    self.in_cond = cond;
                    self.expect(T::RBracket, "`]`");
                    let r = self.nodes[i as usize];
                    e = if r.kind == K::Range && r.flags & PAREN == 0 {
                        // Checking the ends branches.
                        let up = self.up(CF, &[e, i]);
                        self.mk(K::Part, r.op, start, self.lx.prev_end, [e, r.a, r.b], up)
                    } else {
                        let up = self.up(0, &[e, i]);
                        self.mk(K::Index, 0, start, self.lx.prev_end, [e, i, 0], up)
                    };
                }
                _ => return e,
            }
        }
    }

    /// The `0` of `t.0`, or the `0.1` of `t.0.1`, which looks like one number.
    fn parts(&mut self, mut e: u32, start: u32) -> u32 {
        let (mut s, end) = (self.lx.start, self.lx.end);
        let digits = self.src(s, end);
        if !digits.iter().all(|c| c.is_ascii_digit() || *c == b'.') { return self.unexpected("the number of a part") }
        for part in digits.split(|c| *c == b'.') {
            let to = s + part.len() as u32;
            // `t.0.` may go on with a method.
            if !part.is_empty() {
                let up = self.up(0, &[e]);
                e = self.mk(K::Field, 0, start, to, [e, s, to], up);
            } else { self.lx.pos = s as usize - 1; self.lx.end = s - 1; break }
            s = to + 1;
        }
        self.lx.next();
        e
    }
    /// `<T>` after `::`: 1 + its `op`, and its index in `types`.
    fn angles(&mut self) -> [u32; 2] {
        if self.lx.tok != T::Lt { self.unexpected("`<`"); return [0; 2] }
        self.lx.next();
        let op = self.ty(true);
        if !self.fatal && !self.lx.close_angle() { self.unexpected("`>`"); }
        [1 + op as u32, (self.types.len() as u32).wrapping_sub(1)]
    }

    /// The types in `Some::<T>(x)`, `Ok::<T, E>(x)` or `Err::<T, E>(x)`, whose name ends before
    /// the `<`. They go into `types` as that of the whole value, unless something is wrong.
    fn type_of_holder(&mut self, name: (u32, u32)) -> bool {
        let (start, count) = (self.lx.start, if self.src(name.0, name.1) == b"Some" { 1 } else { 2 });
        let mut parts = vec![];
        loop {
            self.lx.next();
            if self.lx.tok == T::Gt && !parts.is_empty() { break }
            let Some(t) = self.whole_ty(true) else { return false };
            parts.push(t);
            if self.lx.tok != T::Comma { break }
        }
        if !self.lx.close_angle() { self.unexpected("`>`"); return false }
        let at = (start, self.lx.prev_end);
        if parts.len() != count {
            let m = format!("there {} here, as in `{}`", if count == 1 { "is one type" } else { "are two types" }, if count == 1 { "Some::<i32>(1)" } else { "Ok::<i32, String>(1)" });
            self.diags.push(diag("wrong-count", at.0, at.1, m));
            return false;
        }
        let last = parts.pop().unwrap_or_default();
        let t = match parts.pop() { Some(t) => Type::Result(Box::new((t, last))), None => Type::Option(Box::new(last)) };
        self.types.push((t, at));
        true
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
        self.lx.next();
        self.arg_list();
        self.in_cond = cond;
        base
    }
    /// The rest of it, up to and with the `)`.
    fn arg_list(&mut self) {
        while self.lx.tok != T::RParen && !self.fatal {
            let e = self.expr(0);
            self.tmp.push(e);
            if self.lx.tok == T::Comma {
                self.lx.next();
            } else if self.lx.tok != T::RParen {
                self.unexpected("`,` or `)`");
            }
        }
        self.lx.next();
    }

    fn primary(&mut self) -> u32 {
        let (start, end) = (self.lx.start, self.lx.end);
        let leaf = Up { flags: 0, depth: 0 };
        match self.lx.tok {
            T::Ident | T::SelfValue | T::SelfType => self.name(),
            T::Int => {
                let s = self.src(start, end);
                self.lx.next();
                self.int(s, start, end)
            }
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
                let e = self.expr(0);
                self.in_cond = cond;
                if self.lx.tok == T::Comma {
                    self.lx.next();
                    self.tmp.push(e);
                    let base = self.tmp.len() - 1;
                    let cond = std::mem::replace(&mut self.in_cond, false);
                    self.arg_list();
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
                // A panic in a macro is located at the macro, not its parentheses.
                if !matches!(n.kind, K::Panic | K::Assert | K::AssertCmp) {
                    n.start = start;
                    n.end = self.lx.prev_end;
                }
                n.flags |= PAREN;
                e
            }
            T::LBrace => self.block(false),
            T::If => self.if_expr(),
            T::While => {
                self.lx.next();
                let c = self.condition();
                let b = self.block(false);
                let up = self.up(CF, &[c, b]);
                self.mk(K::While, 0, start, self.lx.prev_end, [c, b, 0], up)
            }
            T::For => self.for_loop(),
            T::LBracket => self.array(),
            T::Float => {
                let s = self.src(start, end);
                self.lx.next();
                match lex::parse_float(s) {
                    Ok(v) => {
                        let (v, op) = (v.to_bits(), if s.ends_with(b"f64") { Prim::F64 as u8 } else { NO_TY });
                        self.mk(K::Float, op, start, end, [v as u32, (v >> 32) as u32, 0], leaf)
                    }
                    Err((code, msg)) => { self.soft(code, start, end, msg, None); self.err(start, end) }
                }
            }
            T::Loop => {
                self.lx.next();
                let b = self.block(false);
                let up = self.up(CF, &[b]);
                self.mk(K::Loop, 0, start, self.lx.prev_end, [b, 0, 0], up)
            }
            T::Str => {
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
            T::Lifetime => self.stop_unsupported("labels are not supported"),
            T::Const => self.stop_unsupported("`const` blocks are not supported"),
            T::OtherKw => {
                let m = format!("`{}` is not supported", String::from_utf8_lossy(text(&self.lx)));
                self.stop_unsupported(&m)
            }
            T::Underscore => {
                let d = "`_` is not a value; to discard one, write `let _ = ..`".into();
                let next_eq = self.lx.src[end as usize..].trim_ascii_start();
                let fix = (next_eq.starts_with(b"=") && !next_eq.starts_with(b"=="))
                    .then(|| insert(start, "let ", "use `let`"));
                let d = diag_fix("unsupported", start, end, d, fix);
                self.stop(d)
            }
            T::Lt => self.stop_unsupported("paths that start with `<` are not supported; write `Type::name`"),
            _ => self.unexpected("an expression"),
        }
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
                    let known = matches!(suffix, b"i128" | b"u128" | b"f32" | b"f16" | b"f128");
                    let code = if known { "unsupported" } else { "bad-literal" };
                    let m = if known { format!("type `{x}` is not supported") } else { format!("`{x}` is not a number suffix") };
                    self.soft(code, start, end, m, None);
                    return self.err(start, end);
                }
            }
            if op == Prim::F64 as u8 {
                // Only `0b1f64` and `0o1f64` get here, which Rust rejects.
                self.soft("bad-literal", start, end, "an f64 must be written in decimal".into(), None);
                return self.err(start, end);
            }
        }
        self.mk(K::Lit, op, start, end, [v as u32, (v >> 32) as u32, 0], Up { flags: 0, depth: 0 })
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
    fn for_loop(&mut self) -> u32 {
        let start = self.lx.start;
        self.lx.next();
        let p = self.pattern(true);
        self.expect(T::In, "`in`");
        let old = std::mem::replace(&mut self.in_cond, true);
        // Tighter than `..`, so that it ends there.
        let from = self.expr(3);
        let (mut op, mut to) = (range::OTHER, NONE);
        if self.lx.tok == T::DotDot {
            op = match text(&self.lx) { b".." => range::OPEN, b"..=" => range::CLOSED, _ => return self.unexpected("`..` or `..=`") };
            self.lx.next();
            if self.lx.tok == T::LBrace { return self.stop_unsupported("a range without an end is not supported; use `loop`") }
            to = self.expr(3);
        }
        self.in_cond = old;
        let (var, first, flags, list) = self.loop_pattern(p, from);
        let body = self.block(false);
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
    fn array(&mut self) -> u32 {
        let start = self.lx.start;
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        let base = self.tmp.len();
        while self.lx.tok != T::RBracket && !self.fatal {
            let e = self.expr(0);
            if self.lx.tok == T::Semi && self.tmp.len() == base {
                self.lx.next();
                let n = self.expr(0);
                self.expect(T::RBracket, "`]`");
                self.in_cond = cond;
                // Filling it may take a loop.
                let up = self.up(CF, &[e, n]);
                return self.mk(K::Repeat, 0, start, self.lx.prev_end, [e, n, 0], up);
            }
            self.tmp.push(e);
            if self.lx.tok == T::Comma {
                self.lx.next();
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
    fn name(&mut self) -> u32 {
        let (start, mut end, mut hash) = (self.lx.start, self.lx.end, self.lx.hash);
        let first = self.lx.tok;
        self.lx.next();
        let mut name = [0, 0, start, end, hash];
        // The type of the value, if it is given; see `type_of_holder`.
        let mut given = NONE;
        if self.lx.tok == T::PathSep {
            if first == T::SelfValue { return self.stop_unsupported("modules are not supported") }
            while self.lx.tok == T::PathSep {
                name[1] = end;
                self.lx.next();
                if self.lx.tok == T::Lt && self.src(start, end) == b"None" {
                    let [op, ty] = self.angles();
                    return self.mk(K::Nothing, op.wrapping_sub(1) as u8, start, self.lx.prev_end, [ty, 0, 0], Up { flags: 0, depth: 0 });
                }
                if self.lx.tok == T::Lt && matches!(self.src(start, end), b"Some" | b"Ok" | b"Err") {
                    if self.type_of_holder((start, end)) { given = self.types.len() as u32 - 1 }
                    if self.fatal { return self.mk(K::Err, 0, start, end, [0; 3], Up { flags: 0, depth: 0 }) }
                    if self.lx.tok != T::LParen { return self.unexpected("`(`") }
                    name[1] = 0;
                    break;
                }
                if self.lx.tok != T::Ident {
                    let m = if self.lx.tok == T::Lt { "types in a call are not supported here; give the variable its type, as in `let r: Result<i32, String> = Ok(1);`" } else { "this kind of path is not supported" };
                    return self.stop_unsupported(m);
                }
                (end, hash) = (self.lx.end, self.lx.hash);
                name[2] = self.lx.start;
                self.lx.next();
            }
            if name[1] != 0 { name = [start, name[1], name[2], end, hash] }
            if self.lx.tok == T::Not { return self.stop_unsupported("macro paths are not supported; use the bare name") }
        }
        let long = name[1] != 0;
        match self.lx.tok {
            T::LParen if long || first == T::Ident => {
                let base = self.args();
                let mut up = Up { flags: 0, depth: 0 };
                let (a, n) = self.named(name, base, &mut up);
                if given != NONE { self.extra.push(given) }
                self.mk(K::Call, if given == NONE { 0 } else { BIG_TY }, start, self.lx.prev_end, [start, a, n], up)
            }
            T::Not if first == T::Ident => self.macro_call(start, end),
            T::LBrace if !self.in_cond && first != T::SelfValue => self.struct_literal(start, name),
            _ if self.src(start, end) == b"None" => self.mk(K::Nothing, NO_TY, start, end, [0; 3], Up { flags: 0, depth: 0 }),
            T::LBrace if first != T::SelfValue && self.looks_like_fields(start) => {
                let d = diag("syntax", start, end, "a struct literal in a condition needs parentheses around it".into());
                self.stop(d)
            }
            _ if long => {
                let a = self.extra.len() as u32;
                self.extra.extend(name);
                self.mk(K::Long, 0, start, end, [a, 0, 0], Up { flags: 0, depth: 0 })
            }
            _ if first == T::SelfType => self.unexpected("`::` or `{`"),
            _ => self.mk(K::Path, 0, start, end, [start, end, hash], Up { flags: 0, depth: 0 }),
        }
    }

    /// Does `Name { a: ` stand here, with the `{` as the current token?
    fn looks_like_fields(&self, name: u32) -> bool {
        let s = self.lx.src;
        if !s[name as usize].is_ascii_uppercase() { return false }
        let rest = s[self.lx.end as usize..].trim_ascii_start();
        let n = rest.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
        let rest = rest[n..].trim_ascii_start();
        n > 0 && rest.first() == Some(&b':') && rest.get(1) != Some(&b':')
    }

    /// `Name { a: 1, b }` from its `{`.
    fn struct_literal(&mut self, start: u32, name: [u32; NAME]) -> u32 {
        self.lx.next();
        let base = self.tmp.len();
        let mut up = Up { flags: 0, depth: 0 };
        while self.lx.tok != T::RBrace && !self.fatal {
            if self.lx.tok != T::Ident {
                self.tmp.truncate(base);
                if self.lx.tok != T::DotDot { return self.unexpected("a field name") }
                return self.stop_unsupported("`..` in struct literals is not supported; write every field");
            }
            let (s, e, hash) = (self.lx.start, self.lx.end, self.lx.hash);
            self.lx.next();
            let value = if self.lx.tok == T::Colon {
                self.lx.next();
                self.expr(0)
            } else {
                self.mk(K::Path, 0, s, e, [s, e, hash], Up { flags: 0, depth: 0 })
            };
            self.join(&mut up, value);
            self.tmp.extend([s, e, hash, value]);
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
        self.mk(K::Struct, 0, start, self.lx.prev_end, [a, n, NONE], up)
    }

    // -------------------------------------------- Macros

    fn macro_call(&mut self, start: u32, name_end: u32) -> u32 {
        let name = self.src(start, name_end);
        let mac = match name {
            b"println" => Macro::Print(print::STDOUT, true),
            b"print" => Macro::Print(print::STDOUT, false),
            b"eprintln" => Macro::Print(print::STDERR, true),
            b"eprint" => Macro::Print(print::STDERR, false),
            b"format" => Macro::Print(print::STRING, false),
            b"panic" => Macro::Panic,
            b"assert" => Macro::Assert,
            b"assert_eq" => Macro::AssertCmp(CMP),
            b"assert_ne" => Macro::AssertCmp(CMP + 1),
            b"vec" => Macro::Vec,
            b"matches" => Macro::Matches,
            _ => {
                let bang = self.lx.end;
                self.lx.next();
                skip_group(&mut self.lx);
                let m = format!("macro `{}!` is not supported", String::from_utf8_lossy(name));
                self.soft("unsupported", start, bang, m, None);
                return self.err(start, self.lx.prev_end);
            }
        };
        self.lx.next();
        if let Macro::Vec = mac {
            if self.lx.tok != T::LBracket { return self.stop_unsupported("write the elements in brackets, as in `vec![1, 2]`") }
            let id = self.array();
            let n = &mut self.nodes[id as usize];
            if n.kind != K::Err { (n.op, n.start) = (VEC, start) }
            return id;
        }
        if matches!(self.lx.tok, T::LBrace | T::LBracket) {
            return self.stop_unsupported("write macro arguments in parentheses");
        }
        if self.lx.tok != T::LParen { return self.unexpected("`(`") }
        match mac {
            Macro::Vec => NONE,
            Macro::Matches => self.matches(start),
            Macro::Print(op, newline) => self.print(start, op, newline),
            Macro::Panic => {
                let (id, msg) = self.message(start, "explicit panic");
                if self.fatal || id != NONE { return id }
                self.mk(K::Panic, 0, start, self.lx.prev_end, [0, 0, msg], Up { flags: CF, depth: 0 })
            }
            Macro::Assert => {
                let Some([cond]) = self.operands(start, "`assert!` needs a condition") else { return self.err(start, start) };
                let n = self.nodes[cond as usize];
                let (id, msg) = if self.lx.tok == T::Comma && !self.last_comma() { self.message(start, "") } else {
                    let shown = format!("assertion failed: {}", stringify(self.src(n.start, n.end)));
                    self.close();
                    (NONE, self.string(shown))
                };
                if self.fatal { return self.err(start, start) }
                let up = if id == NONE { self.up(CF, &[cond]) } else { self.up(CF, &[cond, id]) };
                self.mk(K::Assert, 0, start, self.lx.prev_end, [cond, id, msg], up)
            }
            Macro::AssertCmp(op) => {
                let Some([a, b]) = self.operands(start, "this macro needs two values to compare") else { return self.err(start, start) };
                let id = if self.lx.tok == T::Comma && !self.last_comma() { self.print_from(start, print::PANIC, false) } else { self.close(); NONE };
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
            if !closed { self.lx.next() }
            if self.lx.tok == T::RParen {
                self.stop(diag("wrong-argument-count", start, self.lx.end, missing.into()));
                return None;
            }
            *e = self.expr(0);
            if !self.fatal && !matches!(self.lx.tok, T::Comma | T::RParen) { self.unexpected("`,` or `)`"); }
            if self.fatal { return None }
        }
        self.in_cond = cond;
        Some(list)
    }
    /// The `)` that ends a macro, perhaps after a comma.
    fn close(&mut self) {
        if self.lx.tok == T::Comma { self.lx.next() }
        self.expect(T::RParen, "`)`");
    }

    /// The message of a panic, from the token before it to the `)` after it: a Print
    /// node, or NONE and a string if no values are in it.
    fn message(&mut self, start: u32, default: &str) -> (u32, u32) {
        let (before, strs) = (self.nodes.len(), self.strs.len());
        if self.lx.tok == T::LParen && self.lx.src[self.lx.pos..].trim_ascii_start().starts_with(b")") {
            self.lx.next();
            self.lx.next();
            return (NONE, self.string(default.into()));
        }
        let id = self.print_from(start, print::PANIC, false);
        let n = self.nodes[id as usize];
        if n.kind != K::Print || n.b > 0 { return (id, 0) }
        // Only text, in at most one piece for each string.
        self.nodes.truncate(before);
        let text: String = self.strs.drain(strs..).collect();
        (NONE, self.string(text))
    }

    fn string(&mut self, s: String) -> u32 {
        self.strs.push(s);
        self.strs.len() as u32 - 1
    }

    /// With `,` current: is it directly followed by `)`?
    fn last_comma(&self) -> bool { self.lx.src[self.lx.pos..].trim_ascii_start().starts_with(b")") }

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
        if !newline || !self.last_comma() { return self.print_from(start, op, newline) }
        self.lx.next();
        self.lx.next();
        let s = self.string("\n".into());
        let a = self.extra.len() as u32;
        self.extra.push(PIECE | s);
        self.mk(K::Print, op, start, self.lx.prev_end, [a, 0, 1], Up { flags: 0, depth: 0 })
    }

    /// A format string and its arguments, from the token before them to the `)` after them.
    fn print_from(&mut self, start: u32, op: u8, newline: bool) -> u32 {
        // `tmp` holds the pieces, each with its format, then the explicit arguments.
        let base = self.tmp.len();
        self.lx.next();
        if self.lx.tok != T::Str { return self.not_literal() }
        let (fs, fe) = (self.lx.start, self.lx.end);
        let errors = self.diags.len();
        self.format(fs, fe);
        let mut bad = self.diags.len() > errors;
        if newline {
            match self.tmp[base..].last_chunk::<2>() {
                Some(&[p, _]) if p & PIECE != 0 => self.strs[(p & !PIECE) as usize].push('\n'),
                _ => { let s = self.string("\n".into()); self.tmp.extend([PIECE | s, 0]) }
            }
        }
        let args = self.tmp.len();
        self.lx.next();
        if self.lx.tok == T::Comma {
            // Reads the arguments as if the comma were the opening parenthesis.
            self.args();
        } else {
            self.expect(T::RParen, "`,` or `)`");
        }
        if self.fatal { self.tmp.truncate(base); return self.err(start, start) }
        let end = self.lx.prev_end;
        let mut up = Up { flags: if op == print::PANIC { CF } else { 0 }, depth: 0 };
        for i in args..self.tmp.len() {
            let n = self.nodes[self.tmp[i] as usize];
            if n.kind == K::Assign && n.flags & PAREN == 0 {
                self.soft("unsupported", n.start, n.end, "named arguments are not supported; put the variable's name in the braces".into(), None);
                bad = true;
            }
            self.join(&mut up, self.tmp[i]);
        }
        // Pieces are `PIECE | string`, HOLE for `{}`, or the node of a `{name}`.
        let given = self.tmp.len() - args;
        let holes = self.tmp[base..args].iter().step_by(2).filter(|&&p| p == HOLE).count();
        if bad {
            self.tmp.truncate(base);
            return self.err(start, end);
        }
        if holes != given {
            let m = format!("the text has {holes} `{{}}`, but {given} arguments were given");
            self.soft("format-arguments", start, end, m, None);
            self.tmp.truncate(base);
            return self.err(start, end);
        }
        if self.tmp.len() - base >= 1 << SPEC || self.specs.len() >= 1 << (31 - SPEC) { return self.stop_unsupported("this is too long for one print") }
        let a = self.extra.len() as u32;
        self.extra.extend_from_slice(&self.tmp[args..]);
        for i in (base..args).step_by(2) {
            let p = self.tmp[i];
            if p & PIECE == 0 && p != HOLE { self.extra.push(p) }
        }
        let n = self.extra.len() as u32 - a;
        let (mut next, mut named) = (0, given as u32);
        for i in (base..args).step_by(2) {
            let (p, spec) = (self.tmp[i], self.tmp[i + 1] << SPEC);
            self.extra.push(if p == HOLE {
                next += 1;
                next - 1 | spec
            } else if p & PIECE != 0 {
                p
            } else {
                named += 1;
                named - 1 | spec
            });
        }
        let pieces = (args - base) as u32 / 2;
        self.tmp.truncate(base);
        self.mk(K::Print, op, start, end, [a, n, pieces], up)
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
        let src = self.src(from, to);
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
    fn no_bidi(&mut self, non_ascii: u8, start: u32, end: u32) {
        if non_ascii >= 0x80 && lex::has_bidi(self.src(start, end)) {
            self.soft("bidi-character", start, end, "string contains a character that changes text direction".into(), None);
        }
    }
    /// An escape, `\r` or NUL at `at` in the string whose text is `from..to`. Returns where it ends.
    fn special(&mut self, from: u32, to: u32, at: usize, format: bool, out: &mut String) -> usize {
        let s = self.src(from, to);
        let off = |i: usize| from + i as u32;
        match s[at] {
            b'\\' => match unescape(&s[at..]) {
                Ok((c, n)) => {
                    let bad = match c {
                        Some('\0') => "NUL characters are not supported in strings",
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
                let m = if c == 0 { "NUL characters are not supported in strings" } else { "bare carriage return in a string; write `\\r`" };
                self.soft("syntax", off(at), off(at + 1), m.into(), None);
                at + 1
            }
        }
    }

    /// The number of a character literal, or of a byte literal without its `b`.
    fn character(&mut self, start: u32, end: u32, byte: bool) -> Option<u32> {
        let s = self.src(start + 1, end - 1);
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

    /// Split a format string literal into pieces on `tmp`: `PIECE | string`,
    /// HOLE, or the node of a captured variable, each followed by its format.
    fn format(&mut self, start: u32, end: u32) {
        let (from, to, raw) = self.inside(start, end);
        let s = self.src(from, to);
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
                    if !out.is_empty() { let k = self.string(std::mem::take(&mut out)); self.tmp.extend([PIECE | k, 0]) }
                    let (name, spec) = match inner.iter().position(|&c| c == b':') {
                        Some(i) => (&inner[..i], spec(text_of(&inner[i + 1..]))),
                        None => (inner.trim_ascii_end(), Ok(Spec::default())),
                    };
                    let ident = !name.is_empty() && !name[0].is_ascii_digit() && name.iter().all(|&c| lex::is_ident(c)) && name != b"_";
                    match spec {
                        Ok(f) if name.is_empty() || ident => {
                            let f = self.spec_index(f);
                            let mut k = HOLE;
                            if ident {
                                let (a, b) = (off(i + 1), off(i + 1 + name.len()));
                                k = self.mk(K::Path, 0, a, b, [a, b, lex::hash(name)], Up { flags: 0, depth: 0 });
                            }
                            self.tmp.extend([k, f]);
                        }
                        Err(m) if name.is_empty() || ident => self.soft("unsupported", off(i), off(i + len + 1), m.into(), None),
                        _ => self.soft("unsupported", off(i), off(i + len + 1), "only a variable's name or nothing can stand here before the `:`; put other values after the text".into(), None),
                    }
                    i += len + 1;
                }
                _ => i = self.special(from, to, i, true, &mut out),
            }
            run = i;
        }
        out.push_str(text(run, s.len()));
        if !out.is_empty() { let k = self.string(out); self.tmp.extend([PIECE | k, 0]) }
        self.no_bidi(non_ascii, start, end);
    }

    fn spec_index(&mut self, f: Spec) -> u32 {
        if self.specs.is_empty() { self.specs.push(Spec::default()) }
        let i = self.specs.iter().position(|s| *s == f).unwrap_or_else(|| { self.specs.push(f); self.specs.len() - 1 });
        i as u32
    }
}

/// A `{}` among the pieces of a format string while it is being parsed.
const HOLE: u32 = PIECE - 1;

fn text_of(s: &[u8]) -> &str { std::str::from_utf8(s).unwrap_or("") }

/// The format after a `:` in braces, or why there is none.
fn spec(s: &str) -> Result<Spec, &'static str> {
    let mut f = Spec::default();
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
        (Some('?'), None) if f.alternate => return Err("`{:#?}` is not supported; use `{:?}`"),
        (Some('?'), None) => f.debug = true,
        (Some(c @ ('x' | 'X' | 'o' | 'b')), None) => f.radix = c as u8,
        (Some('$'), _) => return Err("a width or precision from an argument is not supported"),
        (Some('e' | 'E'), None) => return Err("`{:e}` is not supported"),
        (Some('x' | 'X'), Some('?')) => return Err("`{:x?}` is not supported"),
        _ => return Err("this format is not known; there are `{}`, `{:?}`, `{:>8}`, `{:08.3}`, `{:#x}` and their combinations"),
    }
    Ok(f)
}

/// Decode the escape at the start of `s`: the character (none for a line
/// continuation) and its length, or Err(length of the bad escape).
fn unescape(s: &[u8]) -> Result<(Option<char>, usize), usize> {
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

/// The text of an expression with rustc's spacing, for assertion messages.
fn stringify(src: &[u8]) -> String {
    let Ok(src) = std::str::from_utf8(src) else { return String::new() };
    let mut lx = Lexer::new(src, false);
    let mut out = String::with_capacity(src.len() + 8);
    lx.next();
    // What came before: nothing yet or an operator (so `-` is unary), a unary
    // operator, or a value.
    #[derive(PartialEq, Clone, Copy)]
    enum P { Op, Unary, Open, Name, Value, Brace }
    let mut prev = P::Open;
    while !matches!(lx.tok, T::Eof | T::Bad) {
        let t = lx.tok;
        let s = &src[lx.start as usize..lx.end as usize];
        lx.next();
        if t == T::Comma && lx.tok == T::RParen { continue }
        let macro_bang = t == T::Not && prev == P::Name && lx.tok == T::LParen;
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
            || t == T::LParen && prev == P::Name
            || t == T::LBracket && matches!(prev, P::Name | P::Value)
            || macro_bang
            || t == T::RBrace && out.ends_with('{');
        if !tight { out.push(' ') }
        out.push_str(s);
        prev = if macro_bang { P::Name } else { now };
    }
    out
}
