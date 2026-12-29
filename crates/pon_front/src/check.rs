//! Names and types.
//!
//! One walk in the order of rustc's type checker, because rustc's inference
//! depends on order: a method call needs its receiver's type to be known by
//! then. What depends on the order things run in (initialisation, moves,
//! borrows, mutability) is checked afterwards by `flow`, and only in functions
//! where something here says there may be something to find (`needs_flow`).
use crate::builtin::{self, Arg, BY_MUT, BY_REF, BY_VALUE, CLONE, CONCAT, Gives, Needs, SLICE, TEXT};
use crate::item::{Header, prim};
use crate::parse::*;
use crate::scan::insert;
use crate::types::*;
use crate::{FnSig, Sig, Sigs, consts, diag_fix, library, suggest};
use pon_ir::{Fix, SymId, Ty};
use std::cell::Cell;

mod choice;
mod cover;
mod holder;
pub use choice::Taken;
pub(crate) use choice::{children, first_part};

/// Operators in the order of `Node::op`.
const OPS: [&str; 16] = ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "==", "!=", "<", "<=", ">", ">="];

/// What the context wants from an expression, as in rustc's `Expectation`.
#[derive(Clone, Copy)]
enum Exp {
    None,
    Has(Tv),
    Cast(Tv),
    /// An array of these would do.
    Elem(Tv),
}

/// What a `for` that is not over a range goes over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    /// The elements of a vector, slice or array: by reference, or taken out of it.
    Elements(By),
    Range,
    Chars, CharIndices, Bytes,
    /// The parts of a text between matches of a pattern.
    Split(u32),
    Words, Lines,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By { Value, Ref, RefMut }
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub over: Over,
    /// The vector, text or Range.
    pub of: u32,
    pub reverse: bool,
    pub enumerate: bool,
    /// The number given to `step_by`, or NONE.
    pub step: u32,
    /// It is a `&mut` that the loop uses up.
    pub taken: bool,
}

#[derive(Clone, Copy)]
pub struct Decl {
    pub start: u32,
    pub end: u32,
    hash: u32,
    pub ty: Tv,
    pub mutable: bool,
    /// Declared with a value.
    pub init: bool,
    /// Needs an address: a part of it is borrowed, or indexed by a variable.
    pub mem: bool,
    /// As long as `Checked::keeps` is not set, a text in it lasts for ever.
    fixed: bool,
}

#[derive(Clone, Copy)]
enum Wait {
    /// What this built-in method needs.
    Method(u8),
    Clone,
    Copy,
    /// The elements of an array that a loop takes.
    Elements(u32),
    Equal,
    /// It can be written in this way, or is compared by an assertion.
    Print(Spec),
    Debug,
    /// The error of a `?`, which must be this one of the function.
    Error(Tv),
    /// It is changed through a `&mut`, so it cannot hold references.
    Changed,
}

#[derive(Clone, Copy, PartialEq)]
enum LoopKind { Loop, While, WhileCond }
#[derive(Clone, Copy)]
struct Loop {
    kind: LoopKind,
    /// Type the context wants from `break`, if it wants one.
    want: Option<Tv>,
    /// Type of the breaks so far.
    ty: Tv,
    any_break: bool,
    /// Some break is reached, as far as rustc's type checker can tell.
    may_break: bool,
}

pub struct Checked {
    pub tys: Vec<Tv>,
    pub vars: Vars,
    pub decls: Vec<Decl>,
    /// What is known of each pattern.
    pub pats: Vec<Taken>,
    /// Functions called.
    pub callees: Vec<SymId>,
    /// What loops go over, if not over plain ranges.
    pub heads: Vec<Head>,
    /// Some call changes a value through a reference that is passed on, which no
    /// node flag shows.
    pub passes_mut: bool,
    pub needs_flow: bool,
    /// Some reference is kept, so `flow` has to find out how long each one lasts.
    pub keeps: bool,
    /// As in `Header`.
    pub from: u8,
    pub each: Vec<u8>,
    pub same: [u8; 8],
    pub mixed: u8,
    /// The first so many declarations are the parameters.
    pub params: usize,
}

impl Checked {
    /// Final type of a node; `!` counts as unit.
    #[inline]
    pub fn ty(&self, node: u32) -> Tv { self.vars.settle(self.tys[node as usize]) }
}

pub struct Checker<'p, 'a, 's> {
    p: &'p mut Parser<'a>,
    tt: &'p mut Types<'s>,
    sigs: &'s Sigs,
    ret: Tv,
    /// This function is itself a test.
    is_test: bool,
    /// Where new declarations of variables stand in a constant expression.
    is_const: bool,
    c: Checked,
    /// Declarations in scope, innermost last.
    scope: Vec<u32>,
    loops: Vec<Loop>,
    diverges: bool,
    /// Something in the current expression needs more than one block, which the
    /// parser could not see. Becomes the flag `CF`.
    heavy: bool,
    /// Something in the current block must be freed.
    owning: bool,
    /// A `&` that only the call or operator needs that it stands beside.
    brief: u32,
    lits: Vec<u32>,
    /// Negations whose operand's type was not yet known.
    negs: Vec<u32>,
    casts: Vec<u32>,
    /// What types must have that were not yet known, and where to report it.
    waits: Vec<(Wait, (u32, u32), Tv)>,
    /// Calls of `concat` and `parse` on such: the node, the type of the elements or of the
    /// value, and that of the result or error.
    joins: Vec<(u32, Tv, Tv)>,
    /// All that can be known is, so numbers of any type get the usual one.
    last: bool,
    /// Methods with a result of which it was not known whether it holds a reference.
    late: Vec<u32>,
    /// Array expressions, whose size and element type are checked at the end.
    arrays: Vec<u32>,
    /// Tuples and variants, for the same.
    made: Vec<u32>,
    /// Patterns that must cover all values, or that say what is missing: the Match, Is or Bind,
    /// and the type of the value.
    covers: Vec<(u32, Tv)>,
    /// Patterns that are ranges.
    ranges: Vec<u32>,
    /// What the pattern before a `|` binds, whose names the next must bind too.
    same: Vec<(u32, choice::Mode)>,
    /// Some name in the current pattern is bound as a reference to a part.
    by_ref: bool,
    /// Is the pattern being checked behind a `&` of a pattern?
    behind_and: bool,
    /// Has the arm of the pattern a guard?
    guarded: bool,
    spine: Vec<u32>,
}

impl<'p, 'a, 's> Checker<'p, 'a, 's> {
    pub fn new(p: &'p mut Parser<'a>, tt: &'p mut Types<'s>, ret: Tv, is_test: bool) -> Self {
        let n = p.nodes.len();
        let pats = vec![Taken { ty: ERR, refs: 0 }; p.pats.len()];
        Checker {
            sigs: tt.sigs, p, tt, ret, is_test, is_const: false,
            c: Checked {
                tys: vec![ERR; n], vars: Vars(Vec::with_capacity(16)), decls: Vec::with_capacity(16), pats, callees: Vec::new(),
                heads: Vec::new(), passes_mut: false, needs_flow: false, keeps: false, from: 0, each: Vec::new(), same: [0; 8], mixed: 0, params: 0,
            },
            scope: Vec::with_capacity(16),
            loops: Vec::new(),
            diverges: false,
            heavy: false, owning: false, brief: NONE,
            lits: Vec::with_capacity(16),
            negs: Vec::new(), casts: Vec::new(), waits: Vec::new(), joins: Vec::new(), last: false, late: Vec::new(), arrays: Vec::new(),
            made: Vec::new(), covers: Vec::new(), ranges: Vec::new(), same: Vec::new(), by_ref: false, behind_and: false, guarded: false, spine: Vec::new(),
        }
    }

    pub fn done(self) -> Checked { self.c }

    // -------------------------------------------- Reporting

    #[cold]
    #[inline(never)]
    fn report(&mut self, code: &'static str, (start, end): (u32, u32), msg: String, fix: Option<Fix>) {
        if self.p.diags.len() < 4 * crate::MAX_DIAGS { self.p.diags.push(diag_fix(code, start, end, msg, fix)) }
    }

    /// Report why a type or constant cannot be used, unless that is the fault
    /// of its declaration.
    #[cold]
    fn trouble(&mut self, at: (u32, u32), t: Trouble) { self.tt.report(t, at, self.p.lx.src, &mut self.p.diags) }

    fn node(&self, n: u32) -> Node { self.p.nodes[n as usize] }
    fn span(&self, n: u32) -> (u32, u32) { let n = &self.p.nodes[n as usize]; (n.start, n.end) }
    fn text(&self, (s, e): (u32, u32)) -> String { String::from_utf8_lossy(self.p.src(s, e)).into_owned() }
    fn show(&self, t: Tv) -> String { self.tt.show(&self.c.vars, t) }

    // -------------------------------------------- Types

    fn res(&self, t: Tv) -> Tv { self.c.vars.find(t) }
    fn new_var(&mut self, state: u32) -> Tv {
        self.c.vars.0.push(Cell::new(state));
        VAR + self.c.vars.0.len() as u32 - 1
    }
    // These are for resolved types.
    fn is_int_var(&self, t: Tv) -> bool { is_var(t) && self.c.vars.state(t) == INT }
    fn is_int(&self, t: Tv) -> bool { is_int_ty(t) || self.is_int_var(t) }
    fn is_float(&self, t: Tv) -> bool { t == F64 || is_var(t) && self.c.vars.state(t) == FLOAT }
    fn is_unknown(&self, t: Tv) -> bool { is_var(t) && self.c.vars.state(t) <= ANY }
    fn is_big(&self, t: Tv) -> bool { t >= STRUCT }

    /// Make two types equal, if they can be.
    fn unify(&mut self, a: Tv, b: Tv) -> bool {
        let (a, b) = (self.res(a), self.res(b));
        if a == b || a == ERR || b == ERR { return true }
        // Bind an unknown before a number, and otherwise the newer variable,
        // which keeps paths short.
        let a_first = is_var(a) && (!is_var(b) || self.is_unknown(a) || !self.is_unknown(b) && a > b);
        let (v, other) = if a_first { (a, b) } else { (b, a) };
        if !is_var(v) {
            let (Some(a), Some(b)) = (self.tt.get(a), self.tt.get(b)) else { return false };
            if a.kind != b.kind || a.len != b.len { return false }
            if !a.kind.is_compound() { return self.unify(a.elem, b.elem) }
            return (0..a.len as usize).all(|i| { let (p, q) = (self.tt.parts_of(a)[i], self.tt.parts_of(b)[i]); self.unify(p, q) });
        }
        let state = self.c.vars.state(v);
        if state == INT && !self.is_int(other) || state == FLOAT && !self.is_float(other) { return false }
        if self.is_big(other) && self.contains(other, v) { return false }
        if state == ANY_NEVER && is_var(other) && self.c.vars.state(other) == ANY {
            self.c.vars.set(other, ANY_NEVER);
        }
        self.c.vars.set(v, other);
        true
    }

    /// Is the variable `v` part of the type `t`?
    fn contains(&self, t: Tv, v: Tv) -> bool { self.tt.any(&self.c.vars, t, &|t| t == v) }

    /// Require `node`, of type `found`, to have type `want`; `!` always does. References
    /// may turn into others, as in Rust.
    fn coerce(&mut self, node: u32, found: Tv, want: Tv) -> bool {
        let (f, w) = (self.res(found), self.res(want));
        if w >= DEF && f != NEVER && f != ERR && self.is_reference(w) {
            if self.is_unknown(f) { return self.unify(f, w) }
            self.keep(node, w);
            return self.refer(node, f, w, false);
        }
        if self.tt.is_compound(f) { self.keep(node, f) }
        if f == w || f == ERR || w == ERR { return true }
        if f == NEVER {
            if self.is_unknown(w) { self.c.vars.set(w, ANY_NEVER) }
            return true;
        }
        if f >= DEF && is_var(w) { self.keep(node, f) }
        if self.unify(f, w) { return true }
        self.mismatch(node, f, w, false);
        false
    }
    fn is_reference(&self, t: Tv) -> bool { t == REF_STR || self.tt.is_ref(t) }

    /// The value of a node, if it is of a reference type, goes where it lasts longer than
    /// one call or operator.
    fn keep(&mut self, node: u32, t: Tv) {
        if !self.c.keeps && self.tt.holds(&self.c.vars, t) && !self.is_fixed(node) { (self.c.keeps, self.c.needs_flow) = (true, true) }
    }
    /// Is it surely text that lasts for ever, or something with only such references?
    fn is_fixed(&self, id: u32) -> bool {
        let n = self.node(id);
        let t = self.res(self.c.tys[id as usize]);
        let (text, part) = (t == REF_STR, |c: &Self, id: u32| !c.tt.holds(&c.c.vars, c.res(c.c.tys[id as usize])) || c.is_fixed(id));
        match n.kind {
            K::Str | K::Nothing => true,
            K::Tuple | K::Variant => (n.a..n.a + n.b).all(|i| part(self, self.p.extra[i as usize])),
            K::Match => (0..n.c).all(|i| self.is_fixed(self.p.extra[(n.b + 3 * i + 2) as usize])),
            K::Try => self.is_fixed(n.a),
            K::Block => n.c != NONE && self.is_fixed(n.c),
            K::If => n.c != NONE && self.is_fixed(n.b) && self.is_fixed(n.c),
            K::Path => n.c != NONE && (text || self.tt.is_compound(t)) && self.c.decls[n.c as usize].fixed,
            // Fields and elements hold only such.
            K::Field if self.tt.is_compound(self.behind(self.res(self.c.tys[n.a as usize]))) => self.is_fixed(n.a),
            K::Field | K::Index | K::Deref => text,
            _ => false,
        }
    }
    /// The expression that gives a block its value.
    fn tail(&self, mut id: u32) -> u32 {
        loop {
            let n = &self.p.nodes[id as usize];
            if n.kind != K::Block || n.c == NONE { return id }
            id = n.c;
        }
    }

    #[cold]
    #[inline(never)]
    fn mismatch(&mut self, mut node: u32, found: Tv, want: Tv, operand: bool) {
        // Point at the value itself rather than at the block around it.
        node = self.tail(node);
        if self.tt.is_ref(found) { return self.wants_value(node, found, want) }
        let n = self.node(node);
        let msg = format!("expected `{}`, found `{}`", self.show(want), self.show(found));
        let number = |t| is_int_ty(t) || t == F64;
        let (wanted, kind) = (self.tt.get(want), self.tt.kind(found));
        // Something written after the value turns it into what is wanted.
        let after = |c: &Self, what: &str, description: &str| {
            let s = c.text((n.start, n.end));
            let s = if c.is_operand(n) { s } else { format!("({s})") };
            Some(Fix { description: description.into(), start: n.start, end: n.end, replacement: format!("{s}{what}") })
        };
        let quoted = |c: &Self, before: &str, quote: char| {
            let s = c.text((n.start + 1, n.end - 1));
            let s = if quote == '"' && s == "\"" { "\\\"".into() } else { s };
            Some(Fix { description: "write it as what is expected".into(), start: n.start, end: n.end, replacement: format!("{before}{quote}{s}{quote}") })
        };
        let one = n.kind == K::Str && self.p.strs[n.a as usize].chars().count() == 1;
        let fix = if want == STRING && (found == REF_STR || found == CHAR) {
            after(self, ".to_string()", "make a `String` of it")
        } else if want == CHAR && one {
            let s = self.text((n.start, n.end));
            let inner = if s == "\"'\"" { "\\'" } else if s == "\"\\\"\"" { "\"" } else { s.trim_start_matches(['r', '#', '"']).trim_end_matches(['#', '"']) };
            Some(Fix { description: "write a character".into(), start: n.start, end: n.end, replacement: format!("'{inner}'") })
        } else if want == REF_STR && n.kind == K::Char {
            quoted(self, "", '"')
        } else if want == U8 && n.kind == K::Char && n.a < 128 {
            quoted(self, "b", '\'')
        } else if let (Some(Def { kind: Kind::Vec, elem, .. }), Some(Kind::Array)) = (wanted, kind) && matches!(n.kind, K::Array | K::Repeat)
            && self.tt.get(found).is_some_and(|f| self.unify(f.elem, elem)) {
            Some(insert(n.start, "vec!", "make a vector"))
        } else if self.is_float(want) && self.is_int_var(found) && self.plain_number(n) {
            Some(insert(n.end, ".0", "write it as a decimal number"))
        } else if let Some(Def { kind: Kind::Option | Kind::Result, .. }) = wanted && !matches!(kind, Some(Kind::Option | Kind::Result))
            && let part = self.tt.parts_of(wanted.unwrap_or(Def { kind: Kind::Str, elem: 0, len: 0 }))[0] && self.unify(found, part) {
            let name = if self.tt.kind(want) == Some(Kind::Option) { "Some" } else { "Ok" };
            Some(Fix { description: format!("make a `{name}` of it"), start: n.start, end: n.end, replacement: format!("{name}({})", self.text((n.start, n.end))) })
        } else {
            (number(found) && number(want)).then(|| self.cast_fix(node, want, operand))
        };
        self.report("type-mismatch", self.span(node), msg, fix);
    }

    /// Can `.name()` be written after it, and is it all that this is about?
    fn is_operand(&self, n: Node) -> bool {
        n.flags & PAREN != 0 || !matches!(n.kind, K::Bin | K::Same | K::Concat | K::And | K::Or | K::Cast | K::Neg | K::Not | K::Deref | K::Ref | K::Return
            | K::Break | K::Assign | K::AssignOp | K::Range)
    }

    /// A literal that `.0` makes a decimal number.
    fn plain_number(&self, n: Node) -> bool {
        n.kind == K::Lit && n.op == NO_TY && self.p.src(n.start, n.end).iter().all(|c| c.is_ascii_digit() || *c == b'_')
    }

    /// Replace a node by a cast of it. `operand`: it sits beside an operator.
    fn cast_fix(&self, node: u32, to: Tv, operand: bool) -> Fix {
        let n = self.node(node);
        let mut s = self.text((n.start, n.end));
        let simple = n.flags & PAREN != 0
            || !matches!(n.kind, K::Bin | K::Same | K::Concat | K::And | K::Or | K::If | K::Block | K::While | K::For | K::Loop | K::Return | K::Break);
        if !simple { s = format!("({s})") }
        let to = self.show(to);
        s = if operand { format!("({s} as {to})") } else { format!("{s} as {to}") };
        Fix { description: format!("convert to `{to}`"), start: n.start, end: n.end, replacement: s }
    }

    // -------------------------------------------- Functions and blocks

    /// `params` are the types in `h`.
    pub fn function(&mut self, h: &Header, params: &[Tv], body: u32) {
        for (p, &ty) in h.params.iter().zip(params) {
            let i = self.declare(p.name, p.hash, ty, p.mutable, true);
            self.c.decls[i as usize].fixed = p.ty == crate::Type::StaticStr;
            if p.wild { self.scope.pop(); }
            debug_assert_eq!(i as usize + 1, self.c.decls.len());
        }
        let t = self.expr(body, Exp::Has(self.ret));
        if h.params.iter().any(|q| q.apart) { self.same_parameters(h, self.node(self.node(body).c).start) }
        let ret = self.ret;
        let b = self.node(body);
        if b.c == NONE && t == UNIT && ret != UNIT {
            self.no_value(b);
        } else {
            self.coerce(body, t, ret);
        }
        self.finish();
    }

    /// No name may be there twice in the parameters, whose patterns end before `body`.
    #[cold]
    fn same_parameters(&mut self, h: &Header, body: u32) {
        let mut names: Vec<(u32, (u32, u32))> = h.params.iter().enumerate().filter(|q| !q.1.apart && !q.1.wild).map(|(i, q)| (i as u32, q.name)).collect();
        names.extend(self.p.pats.iter().filter(|p| p.kind == P::Bind && p.start < body).map(|p| (p.b, (self.p.extra[p.a as usize], self.p.extra[p.a as usize + 1]))));
        names.sort_by_key(|n| n.1);
        for (i, &(d, at)) in names.iter().enumerate() {
            // Those of one `|` pattern are one variable.
            if names[..i].iter().any(|o| o.0 != d && self.text(o.1) == self.text(at)) {
                return self.report("duplicate-name", at, format!("`{}` is the name of two parameters", self.text(at)), None);
            }
        }
    }

    /// Check a constant expression that must have the type `ty`.
    pub fn constant(&mut self, e: u32, ty: Tv) {
        self.is_const = true;
        let t = self.expr(e, Exp::Has(ty));
        self.coerce(e, t, ty);
        self.finish();
    }

    /// The body ends without the value it must return.
    #[cold]
    fn no_value(&mut self, b: Node) {
        if self.ret == ERR { return }
        let msg = format!("this function must return `{}`, but its body ends without a value", self.show(self.ret));
        let mut fix = None;
        if b.b > 0 {
            let last = self.p.extra[(b.a + b.b - 1) as usize];
            let n = self.node(last);
            let t = self.res(self.c.tys[last as usize]);
            let fits = t == self.ret || self.is_int_var(t) && is_int_ty(self.ret) || self.is_float(t) && self.is_float(self.ret);
            let rest = &self.p.src(0, b.end)[n.end as usize..];
            if n.kind != K::Let && n.flags & SEMI != 0 && fits && rest.starts_with(b";") {
                fix = Some(Fix { description: "remove `;`".into(), start: n.end, end: n.end + 1, replacement: String::new() });
            }
        }
        self.report("missing-return", (b.end - 1, b.end), msg, fix);
    }

    /// Checks that had to wait until every type was known.
    fn finish(&mut self) {
        self.last = true;
        self.link();
        for id in std::mem::take(&mut self.late) { self.gives(id, self.c.tys[id as usize]) }
        // After an error, a type that is still open may only be so because of it.
        let clean = self.p.diags.is_empty() && !self.tt.blocked;
        for i in 0..self.casts.len() {
            let n = self.node(self.casts[i]);
            let from = self.res(self.c.tys[n.a as usize]);
            if self.is_unknown(from) {
                if clean && self.c.vars.state(from) == ANY { self.unknown_type(n.a) }
            } else {
                self.cast_types(self.casts[i], from, n.op as Tv);
            }
        }
        for i in 0..self.negs.len() {
            let n = self.negs[i];
            let t = self.res(self.c.tys[n as usize]);
            if !is_var(t) { self.negate(n, t); }
        }
        for i in 0..self.lits.len() {
            let id = self.lits[i];
            let n = &self.p.nodes[id as usize];
            let v = n.a as u64 | (n.b as u64) << 32;
            // Nothing is too large for i32 and larger types here.
            if v < 128 { continue }
            let mut t = self.res(self.c.tys[id as usize]);
            if !is_int_ty(t) {
                if t == ERR || !clean { continue }
                t = I32;
            }
            let (max, signed) = limit(t);
            // `-2147483648` is fine although 2147483648 is not.
            if v > max.saturating_add((signed && n.flags & NEGLIT != 0) as u64) {
                let msg = format!("this number does not fit in `{}`", self.show(t));
                self.report("literal-out-of-range", self.span(id), msg, None);
            }
        }
        if !clean { return }
        for (wait, at, t) in std::mem::take(&mut self.waits) {
            // One that is still open is reported below.
            if !self.is_open(t) || matches!(wait, Wait::Error(_)) { self.waited(wait, at, self.res(t)) }
        }
        for i in 0..self.arrays.len() {
            let id = self.arrays[i];
            let t = self.res(self.c.tys[id as usize]);
            let mut elem = t;
            while let Some(d) = self.tt.get(elem).filter(|d| matches!(d.kind, Kind::Array | Kind::Vec)) { elem = self.res(d.elem) }
            if self.tt.any(&self.c.vars, elem, &|t| self.tt.is_ref(t)) {
                self.report("unsupported", self.span(id), "references cannot be elements of arrays or vectors; keep the values themselves, or their indexes".into(), None);
                continue;
            }
            if self.is_open(t) {
                self.report("unknown-type", self.span(id), "cannot tell the type of the elements; write it, as in `let v: Vec<i32> = ..;`".into(), None);
            } else if Types::too_big(self.tt.layout(&self.c.vars, t)) {
                self.report("unsupported", self.span(id), TOO_BIG.into(), None);
            }
        }
        for i in 0..self.made.len() {
            let id = self.made[i];
            let t = self.res(self.c.tys[id as usize]);
            if self.is_open(t) {
                let m = format!("cannot tell the whole type of this, only `{}`; write it, as in `let x: Option<i32> = None;`", self.show(t));
                self.report("unknown-type", self.span(id), m, None);
            } else if Types::too_big(self.tt.layout(&self.c.vars, t)) { self.report("unsupported", self.span(id), TOO_BIG.into(), None) }
        }
        let told = !self.p.diags.is_empty();
        for i in 0..self.c.decls.len() {
            let d = self.c.decls[i];
            let t = self.res(d.ty);
            if is_var(t) && self.c.vars.state(t) == ANY || !told && self.is_open(t) {
                let msg = format!("cannot tell the type of `{}`; write it, as in `let {0}: i32;`", self.text((d.start, d.end)));
                self.report("unknown-type", (d.start, d.end), msg, None);
            }
        }
        if self.p.diags.is_empty() { self.cover() }
    }

    /// Check what had to wait for a type.
    #[cold]
    fn waited(&mut self, wait: Wait, at: (u32, u32), t: Tv) {
        match wait {
            Wait::Method(op) => self.require(op, at, t),
            Wait::Clone => self.cloned(at, t),
            Wait::Copy => self.copied(at, t),
            Wait::Elements(id) => self.elements(id),
            Wait::Equal => self.equal(at, t),
            Wait::Print(spec) => self.printable(at, t, &spec),
            Wait::Debug => self.debugged(at, t),
            Wait::Error(want) => self.same_error(at, t, want),
            Wait::Changed => self.changed(at, t),
        }
    }

    /// Is part of this type still not known at all?
    fn is_open(&self, t: Tv) -> bool { self.tt.any(&self.c.vars, t, &|t| is_var(t) && self.c.vars.state(t) == ANY) }
    /// The type in `t` that is the reason why it has not some property.
    fn blame(&self, t: Tv, has: impl Fn(&Types, &Vars, Tv) -> bool) -> Tv {
        let mut t = self.res(t);
        while t < STR && let Some(d) = self.tt.get(t) {
            let part = if d.kind.is_compound() { self.tt.parts_of(d).iter().find(|p| !has(self.tt, &self.c.vars, **p)).copied() } else { Some(d.elem) };
            let Some(part) = part else { break };
            t = self.res(part);
        }
        t
    }

    #[cold]
    fn unknown_type(&mut self, n: u32) {
        let t = self.res(self.c.tys[n as usize]);
        if t == NEVER || is_var(t) && self.c.vars.state(t) == ANY_NEVER {
            self.report("no-value", self.span(n), "this never produces a value, so it cannot be used here".into(), None);
        } else if t != ERR {
            self.report("unknown-type", self.span(n), "the type of this value must be known here".into(), None);
        }
    }

    fn declare(&mut self, name: (u32, u32), hash: u32, ty: Tv, mutable: bool, init: bool) -> u32 {
        if self.sigs.any_consts() && let Some((_, Sig::Const(_))) = self.sigs.lookup_hashed(self.p.src(name.0, name.1), hash) {
            let m = format!("`{}` is a constant, so a variable cannot have this name", self.text(name));
            self.report("reserved-name", name, m, None);
        }
        let i = self.c.decls.len() as u32;
        // One that stands for a whole pattern is as good as the value itself.
        let mutable = mutable || !self.p.src(name.0, name.1).iter().all(|c| crate::lex::is_ident(*c));
        self.c.decls.push(Decl { start: name.0, end: name.1, hash, ty, mutable, init, mem: false, fixed: false });
        self.scope.push(i);
        i
    }

    /// The innermost declaration of a name.
    #[inline]
    fn find(&self, start: u32, end: u32, hash: u32) -> Option<u32> {
        let name = self.p.src(start, end);
        self.scope.iter().rev().copied().find(|&i| {
            let d = &self.c.decls[i as usize];
            d.hash == hash && self.p.src(d.start, d.end) == name
        })
    }

    fn block(&mut self, b: Node, exp: Exp) -> Tv {
        let base = self.scope.len();
        for i in b.a..b.a + b.b {
            let s = self.p.extra[i as usize];
            let n = self.node(s);
            if n.kind == K::Let {
                self.let_stmt(s, n);
            } else if n.kind == K::Bind {
                self.let_pattern(s, n);
            } else if n.flags & SEMI != 0 {
                // A reference may be a statement, though it is of no use.
                if n.kind == K::Ref { self.any(s, Exp::None); } else { self.expr(s, Exp::None); }
            } else {
                let t = self.expr(s, Exp::Has(UNIT));
                self.coerce(s, t, UNIT);
            }
        }
        let t = if b.c != NONE {
            let t = self.expr(b.c, exp);
            if t == NEVER { self.assumed(exp) } else { t }
        } else if self.diverges {
            NEVER
        } else {
            UNIT
        };
        self.scope.truncate(base);
        t
    }

    /// The type written as `op`, or for `BIG_TY` that at `i` in `types`.
    fn written(&mut self, op: u8, i: u32) -> Option<Tv> {
        match op {
            NO_TY => None,
            ERR_TY => Some(ERR),
            BIG_TY => {
                let i = i as usize;
                let at = self.p.types[i].1;
                let owner = self.p.owner.unwrap_or("");
                if self.p.types[i].0 == crate::Type::Open { return None }
                self.tt.open = (0..self.p.types[i].0.open()).map(|_| self.new_var(ANY)).collect();
                let r = self.tt.resolve(&self.p.types[i].0, owner, At::Let);
                Some(r.unwrap_or_else(|t| { self.trouble(at, t); ERR }))
            }
            t => Some(t as Tv),
        }
    }

    fn let_stmt(&mut self, id: u32, n: Node) {
        let e = n.a as usize;
        let (name, hash) = ((self.p.extra[e], self.p.extra[e + 1]), self.p.extra[e + 2]);
        let ann = self.written(n.op, self.p.extra[e + 3]);
        let mut ty = ann.unwrap_or(ERR);
        if n.b != NONE {
            // `let` hides an outer divergence from its value, as every expression does.
            let t = self.expr(n.b, ann.map_or(Exp::None, Exp::Has));
            if let Some(a) = ann {
                self.coerce(n.b, t, a);
            } else {
                self.keep(n.b, self.res(t));
                ty = if t == NEVER { self.new_var(ANY_NEVER) } else { t };
            }
            if ty >= DEF && self.tt.holds(&self.c.vars, self.res(ty)) { self.extend(n.b, true) }
        } else {
            self.c.needs_flow = true;
            if ann.is_none() { ty = self.new_var(ANY) }
            self.owning |= self.tt.owns(&self.c.vars, ty);
        }
        if n.flags & WILD != 0 { return }
        let d = self.declare(name, hash, ty, n.flags & MUT != 0, n.b != NONE);
        self.c.decls[d as usize].fixed = true;
        self.p.nodes[id as usize].c = d;
    }

    /// The value of a `let`: a temporary value that a `&` in it borrows lasts as long as the
    /// variable. `always`: this is evaluated whenever the `let` is.
    fn extend(&mut self, id: u32, always: bool) {
        let n = self.node(id);
        match n.kind {
            K::Ref => {
                let mut of = n.a;
                while let K::Field | K::Index | K::Part | K::Deref = self.node(of).kind { of = self.node(of).a }
                self.p.nodes[id as usize].op |= if always || !self.tt.owns(&self.c.vars, self.c.tys[of as usize]) { LASTS } else { SOMETIMES };
            }
            K::Block if n.c != NONE => self.extend(n.c, always),
            K::If if n.c != NONE => { self.extend(n.b, false); self.extend(n.c, false) }
            K::Match => for i in 0..n.c { self.extend(self.p.extra[(n.b + 3 * i + 2) as usize], false) },
            K::Tuple | K::Variant => for i in n.a..n.a + n.b { self.extend(self.p.extra[i as usize], always) },
            _ => {}
        }
    }

    // -------------------------------------------- Expressions

    /// Check an expression used for its value, which may be a reference.
    fn expr(&mut self, id: u32, exp: Exp) -> Tv {
        let t = self.any(id, exp);
        if t >= DEF && self.tt.is_unsized(t) { return self.unsized_value(id, t, exp) }
        t
    }

    /// A slice or `str` used as if it were a value.
    #[cold]
    #[inline(never)]
    fn unsized_value(&mut self, id: u32, t: Tv, exp: Exp) -> Tv {
        let n = self.node(id);
        self.c.tys[id as usize] = ERR;
        let text = t == STR;
        let want = match exp { Exp::Has(w) if self.res(w) != ERR && !self.is_unknown(self.res(w)) => Some(self.res(w)), _ => None };
        let owned = want.and_then(|w| self.tt.kind(w)) == Some(if text { Kind::String } else { Kind::Vec });
        // `s[1..]` or `v[1..]` wants a `&`, or to be copied.
        let mut fix = Fix {
            description: "make a value of its own".into(), start: n.start, end: n.end,
            replacement: format!("{}{}", self.text((n.start, n.end)), if text { ".to_string()" } else { ".to_vec()" }),
        };
        let msg = match want {
            Some(w) if owned => format!("expected `{}`, found `{}`", self.show(w), self.show(t)),
            _ => {
                if want.is_none_or(|w| self.is_reference(w)) { fix = insert(n.start, "&", "borrow it") }
                format!("{} has no fixed size, so it cannot be a value; borrow it with `&`, or copy it", if text { "a `str`" } else { "a slice" })
            }
        };
        self.report("unsized-value", (n.start, n.end), msg, Some(fix));
        ERR
    }

    /// Report a reference where the value of type `want` is needed.
    #[cold]
    #[inline(never)]
    fn wants_value(&mut self, id: u32, t: Tv, want: Tv) {
        let n = self.node(id);
        let Some(d) = self.tt.get(t) else { return };
        let elem = self.res(d.elem);
        let text = elem == STR || elem == STRING || elem == REF_STR;
        let slice = self.tt.kind(elem) == Some(Kind::Slice);
        let simple = n.kind == K::Path;
        let owned = text && want == STRING || self.unify(want, elem)
            || matches!((self.tt.get(want), self.tt.get(elem)), (Some(a), Some(b)) if a.kind == Kind::Vec && b.kind == Kind::Slice && self.unify(a.elem, b.elem));
        let name = self.text((n.start, n.end));
        let fix = |description: &str, replacement: String| Some(Fix { description: description.into(), start: n.start, end: n.end, replacement });
        let own = |after: &str| fix("make a value of its own", format!("{}{after}", if n.kind == K::Ref && name.starts_with('&') { name[1..].trim_start() } else { &name }));
        let fix = if !owned { None } else if n.kind == K::Ref && self.node(n.a).kind != K::Part {
            // `&x` where `x` or `x.clone()` was meant.
            let inner = self.node(n.a);
            let place = matches!(inner.kind, K::Path | K::Field | K::Index | K::Deref) && !self.tt.is_copy(&self.c.vars, elem);
            let s = self.text((inner.start, inner.end));
            fix("use the value itself", if place { format!("{s}.clone()") } else { s })
        } else if let Some(star) = self.star(id, t) {
            Some(star)
        } else if text {
            own(".to_string()")
        } else if slice && self.tt.is_clone(&self.c.vars, elem) {
            own(".to_vec()")
        } else if simple && self.tt.is_clone(&self.c.vars, elem) {
            own(".clone()")
        } else { None };
        self.report("type-mismatch", (n.start, n.end), format!("expected `{}`, found `{}`", self.show(want), self.show(t)), fix);
    }
    /// `*` before a variable that refers to something Copy.
    fn star(&self, id: u32, t: Tv) -> Option<Fix> {
        let (n, elem) = (self.node(id), self.behind(t));
        let fine = n.kind == K::Path && self.tt.is_ref(t) && self.tt.is_copy(&self.c.vars, elem) && !self.tt.is_unsized(elem);
        fine.then(|| insert(n.start, "*", "use what it refers to"))
    }

    /// Check an expression that may also be a reference or a slice.
    fn any(&mut self, id: u32, exp: Exp) -> Tv {
        let n = self.node(id);
        if !self.joins.is_empty() { self.link() }
        // Half of all expressions need no more than this.
        if let K::Path | K::Lit = n.kind {
            let t = if n.kind == K::Path { self.path(id, n) } else { self.number(id, n, exp) };
            if t >= STRUCT && !self.owning { self.owning = self.tt.owns(&self.c.vars, t) }
            self.c.tys[id as usize] = t;
            return t;
        }
        let (outer, heavy) = (std::mem::replace(&mut self.diverges, false), std::mem::replace(&mut self.heavy, false));
        let t = match n.kind {
            K::Path | K::Lit => ERR,
            K::Bool => BOOL,
            K::Char => CHAR,
            K::Str => REF_STR,
            K::Unit => UNIT,
            K::Float => match exp {
                Exp::Has(t) | Exp::Cast(t) if self.res(t) == F64 => F64,
                _ if n.op != NO_TY => F64,
                _ => self.new_var(FLOAT),
            },
            K::Err | K::Let | K::Bind | K::Const | K::Make | K::Variant | K::Exit | K::Raw => ERR,
            K::Bin | K::Same | K::Concat => self.binary(id),
            K::Not | K::Neg => self.unary(id, n, exp),
            K::And | K::Or => self.logic(id),
            K::Cast => self.cast(id, n),
            K::Method => self.method(id, n),
            K::Call => self.call(id, n, exp),
            K::Assign | K::AssignOp => self.assign(n),
            K::Long => self.long(id, n),
            K::Field => self.field(id, n),
            K::Index => self.index(n),
            K::Part => self.slice_part(n),
            K::Range => {
                for e in [n.a, n.b] { if e != NONE { self.expr(e, Exp::None); } }
                self.report("unsupported", (n.start, n.end), "a range is only supported after `in`, and in brackets as in `v[a..b]`".into(), None);
                ERR
            }
            K::Deref => self.deref(n),
            K::Ref => self.reference(id, n, exp),
            K::Struct => self.literal(id, n),
            K::Tuple => self.tuple(id, n, exp),
            K::Nothing => self.nothing(id, n, exp),
            K::Is => self.let_condition(id, n),
            K::Match => self.match_expr(id, n, exp),
            K::Try => self.attempt(id, n),
            K::Array => self.array(id, n, exp),
            K::Repeat => self.repeat(id, n, exp),
            K::Block => self.block(n, exp),
            K::If => self.if_expr(id, exp),
            K::While => self.while_loop(n),
            K::For => self.for_loop(n),
            K::Loop => self.loop_expr(n, exp),
            K::Break => self.break_expr(id, n),
            K::Continue => {
                match self.loops.last().map(|l| l.kind) {
                    None => self.report("outside-loop", (n.start, n.end), "`continue` outside of a loop".into(), None),
                    Some(LoopKind::WhileCond) => self.jump_in_condition(n),
                    _ => {}
                }
                NEVER
            }
            K::Return => self.return_expr(n),
            K::Print => self.print(n),
            K::Assert => {
                self.known_if_variable(n.a);
                let t = self.expr(n.a, Exp::Has(BOOL));
                self.coerce(n.a, t, BOOL);
                if n.b != NONE { let d = self.diverges; self.any(n.b, Exp::None); self.diverges = d }
                UNIT
            }
            K::AssertCmp => self.assert_cmp(n, id),
            K::Panic => NEVER,
        };
        self.diverges |= outer || t == NEVER;
        if t >= STRUCT && !self.owning { self.owning = self.tt.owns(&self.c.vars, t) }
        // What it owns is freed at its end, if it is there.
        if n.kind == K::Block { self.heavy |= self.owning }
        if self.heavy { self.p.nodes[id as usize].flags |= CF }
        self.heavy |= heavy;
        self.c.tys[id as usize] = t;
        if t >= DEF && matches!(n.kind, K::Block | K::If | K::Match | K::Loop) { self.keep(id, self.res(t)) }
        t
    }

    fn number(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.lits.push(id);
        let hint = match exp { Exp::Cast(CHAR) => U8, Exp::Has(t) | Exp::Cast(t) => self.res(t), _ => ERR };
        if n.op != NO_TY { n.op as Tv } else if is_int_ty(hint) { hint } else { self.new_var(INT) }
    }

    fn path(&mut self, id: u32, n: Node) -> Tv {
        let Some(d) = self.find(n.a, n.b, n.c) else {
            if let Some((sym, Sig::Const(_))) = self.sigs.lookup_hashed(self.p.src(n.a, n.b), n.c) {
                return self.named_constant(id, sym);
            }
            self.p.nodes[id as usize].c = NONE;
            return self.unknown_name((n.a, n.b), n.c);
        };
        self.p.nodes[id as usize].c = d;
        let t = self.res(self.c.decls[d as usize].ty);
        self.c.needs_flow |= t >= STRUCT && !self.tt.is_copy(&self.c.vars, t);
        t
    }

    /// Replace a node by the value of a constant.
    fn named_constant(&mut self, id: u32, sym: SymId) -> Tv {
        match self.tt.constant(sym) {
            Ok((REF_STR, i)) => {
                self.p.strs.push(self.tt.texts[i as usize].clone());
                let n = &mut self.p.nodes[id as usize];
                (n.kind, n.a) = (K::Str, self.p.strs.len() as u32 - 1);
                REF_STR
            }
            Ok((t, bits)) => { self.set_constant(id, bits); t }
            Err(e) => {
                self.trouble(self.span(id), e);
                self.p.nodes[id as usize].kind = K::Err;
                ERR
            }
        }
    }
    fn set_constant(&mut self, id: u32, bits: u64) {
        let n = &mut self.p.nodes[id as usize];
        (n.kind, n.a, n.b) = (K::Const, bits as u32, (bits >> 32) as u32);
    }

    #[cold]
    #[inline(never)]
    fn unknown_name(&mut self, at: (u32, u32), hash: u32) -> Tv {
        let name = self.p.src(at.0, at.1);
        match self.sigs.lookup_hashed(name, hash) {
            Some((_, Sig::Struct(s))) => {
                let what = if s.variants.is_some() { "an enum; name one of its variants, as in `{0}::Name`" } else { "a struct; make a value of it with `{0} { .. }`" };
                let m = format!("`{}` is {}", self.text(at), what.replace("{0}", &self.text(at)));
                self.report("not-a-value", at, m, None);
                return ERR;
            }
            Some(_) => {
                let m = format!("`{}` is a function; using one as a value is not supported", self.text(at));
                self.report("unsupported", at, m, None);
                return ERR;
            }
            None => {}
        }
        if name == b"self" {
            self.report("unknown-variable", at, "there is no `self` here, because this function does not take it".into(), None);
            return ERR;
        }
        if let Some(p) = self.inside(name, false) {
            let m = format!("there is no variable `{0}` here; write `{p}{0}`", self.text(at));
            self.report("unknown-variable", at, m, Some(insert(at.0, p, "say where it is")));
            return ERR;
        }
        let near = suggest(name, self.scope.iter().rev().map(|&d| {
            let d = &self.c.decls[d as usize];
            self.p.src(d.start, d.end)
        }).chain(self.sigs.names(|s| matches!(s, Sig::Const(_)))));
        let msg = format!("there is no variable `{}` here", self.text(at));
        self.report("unknown-variable", at, msg, near.map(|s| use_instead(at, s)));
        ERR
    }

    /// What must stand before a field, constant or function of the type around
    /// this `impl`, if there is one of that name.
    fn inside(&self, name: &[u8], call: bool) -> Option<&'static str> {
        let owner = self.p.owner?;
        let this = self.scope.iter().any(|&d| { let d = self.c.decls[d as usize]; self.p.src(d.start, d.end) == b"self" });
        if let Some((_, Sig::Struct(s))) = self.sigs.lookup(owner) && this && !call && s.fields.iter().any(|f| f.name.as_bytes() == name) {
            return Some("self.");
        }
        match self.sigs.lookup(&format!("{owner}::{}", String::from_utf8_lossy(name)))? {
            (_, Sig::Fn(f)) if call && (this || !f.has_self) => Some(if f.has_self { "self." } else { "Self::" }),
            (_, Sig::Const(_)) if !call => Some("Self::"),
            _ => None,
        }
    }

    /// Read the `Name` that ends just before `extra[at]`.
    fn name_before(&self, at: u32) -> [u32; NAME] {
        let mut name = [0; NAME];
        name.copy_from_slice(&self.p.extra[at as usize - NAME..at as usize]);
        name
    }

    /// `i32::MAX`, `std::f64::consts::PI` or `Point::ORIGIN`.
    fn long(&mut self, id: u32, n: Node) -> Tv {
        let [qs, qe, s, e, _] = self.name_before(n.a + NAME as u32);
        let (qualifier, name) = (self.p.src(qs, qe), self.p.src(s, e));
        if let Some(t) = self.variant_name(id, n, self.name_before(n.a + NAME as u32)) { return t }
        if let Some(t) = prim(qualifier) {
            let Some(bits) = consts::builtin(t as Tv, name) else {
                let m = format!("`{}` has no constant `{}` in Pon", self.text((qs, qe)), self.text((s, e)));
                self.report("unsupported", (s, e), m, None);
                return ERR;
            };
            self.set_constant(id, bits);
            return t as Tv;
        }
        let packed: Vec<u8> = qualifier.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
        if packed == b"std::f64::consts" || packed == b"core::f64::consts" {
            let v = match name { b"PI" => std::f64::consts::PI, b"E" => std::f64::consts::E, _ => 0.0 };
            if v != 0.0 {
                self.set_constant(id, v.to_bits());
                return F64;
            }
            self.report("unsupported", (n.start, n.end), "only `PI` and `E` are supported from here".into(), None);
            return ERR;
        }
        if qualifier.contains(&b':') {
            self.report("unsupported", (n.start, n.end), "paths into modules are not supported".into(), None);
            return ERR;
        }
        let Some(t) = self.qualifier((qs, qe)) else { return ERR };
        match self.member(t, name) {
            Some((sym, Sig::Const(_))) => self.named_constant(id, sym),
            Some(_) => {
                let m = format!("`{}` is a function; using one as a value is not supported", self.text((n.start, n.end)));
                self.report("unsupported", (n.start, n.end), m, None);
                ERR
            }
            None if self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) => { self.no_variant(t, (s, e), (n.start, n.end)); ERR }
            None => { self.no_member(t, (s, e), true); ERR }
        }
    }

    /// The struct or enum named before `::`.
    fn qualifier(&mut self, at: (u32, u32)) -> Option<Tv> {
        let name = String::from_utf8_lossy(self.p.src(at.0, at.1));
        let r = match (&*name, self.p.owner) {
            ("Self", Some(owner)) => self.tt.named(owner),
            ("Self", None) => Err(Trouble::Report("unknown-type", "`Self` is only allowed inside `impl`".into(), None)),
            (name, _) => self.tt.named(name),
        };
        r.map_err(|t| self.trouble(at, t)).ok()
    }

    /// Something declared in an `impl` block of a struct.
    fn member(&self, t: Tv, name: &[u8]) -> Option<(SymId, &'s Sig)> {
        let s = self.tt.as_struct(t)?;
        let mut full = Vec::with_capacity(48);
        full.extend_from_slice(self.sigs.name(s.sym).as_bytes());
        full.extend_from_slice(b"::");
        full.extend_from_slice(name);
        self.sigs.lookup_hashed(&full, crate::lex::hash(&full))
    }

    #[cold]
    #[inline(never)]
    fn no_member(&mut self, t: Tv, at: (u32, u32), constant: bool) {
        let owner = self.show(t);
        let near = suggest(self.p.src(at.0, at.1), self.sigs.members(&owner, constant));
        let what = if constant { "constant" } else { "function" };
        let m = format!("`{owner}` has no {what} `{}`", self.text(at));
        self.report(if constant { "unknown-constant" } else { "unknown-function" }, at, m, near.map(|s| use_instead(at, s)));
    }

    fn unary(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let t = self.any(n.a, exp);
        let mut t = self.res(t);
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Ref) {
            let behind = self.res(d.elem);
            // rustc finds out what this gives only after it chose a type for the number.
            if is_var(behind) {
                let star = self.star(n.a, t);
                self.report("unsupported", (n.start, n.end), "the type of the number behind this reference is not known yet; write a `*` before it".into(), star);
                return ERR;
            }
            if behind < PRIMS { t = behind }
        }
        if self.is_unknown(t) {
            self.unknown_type(n.a);
            return ERR;
        }
        if n.kind == K::Neg {
            if t == NEVER { self.unknown_type(n.a); return ERR }
            if is_var(t) { self.negs.push(id); return t }
            return self.negate(id, t);
        }
        if t == UNIT || t == CHAR || self.is_float(t) || self.is_big(t) {
            self.bad_operator("!", (n.start, n.end), t);
            return ERR;
        }
        t
    }

    /// Check a negation once its operand's type is known.
    fn negate(&mut self, id: u32, t: Tv) -> Tv {
        if t == ERR || t == F64 || is_int_ty(t) && limit(t).1 { return t }
        let n = self.node(id);
        if t == BOOL {
            let fix = Fix { description: "use `!`".into(), start: n.start, end: n.start + 1, replacement: "!".into() };
            let fix = (n.flags & PAREN == 0).then_some(fix);
            self.report("bad-operator", (n.start, n.end), "`-` cannot be applied to `bool`".into(), fix);
        } else {
            self.bad_operator("-", (n.start, n.end), t);
        }
        ERR
    }

    #[cold]
    #[inline(never)]
    fn bad_operator(&mut self, op: &str, at: (u32, u32), t: Tv) { self.bad_operand(op, at, t, None) }
    #[cold]
    fn bad_operand(&mut self, op: &str, at: (u32, u32), t: Tv, fix: Option<Fix>) {
        let msg = format!("`{op}` cannot be applied to `{}`", self.show(t));
        self.report("bad-operator", at, msg, fix);
    }

    /// Arithmetic and comparisons. Long chains lean left, so walk that side in a loop.
    fn binary(&mut self, id: u32) -> Tv {
        let base = self.spine.len();
        let mut n = id;
        while self.p.nodes[n as usize].kind == K::Bin {
            self.spine.push(n);
            n = self.p.nodes[n as usize].a;
        }
        let mut t = self.operand(n);
        while self.spine.len() > base {
            let Some(m) = self.spine.pop() else { break };
            let b = self.node(m);
            let r = self.operand(b.b);
            t = self.operator(m, b.op, "", (b.start, b.end), (b.a, t), (b.b, r));
            self.c.tys[m as usize] = t;
            // `any` does this only for the last.
            if self.heavy { self.p.nodes[m as usize].flags |= CF }
        }
        t
    }

    /// Something that is only looked at.
    fn operand(&mut self, id: u32) -> Tv { self.brief = id; self.any(id, Exp::None) }

    /// `assert!(x)` expands to `if !x`, and `!` needs the type of `x` settled.
    fn known_if_variable(&mut self, id: u32) {
        let n = self.node(id);
        if n.kind != K::Path { return }
        let Some(d) = self.find(n.a, n.b, n.c) else { return };
        if self.is_unknown(self.res(self.c.decls[d as usize].ty)) {
            self.report("unknown-type", (n.start, n.end), "the type of this value must be known here".into(), None);
        }
    }

    /// The type of `l op r` at `id`. `eq` is "=" for a compound assignment.
    fn operator(&mut self, id: u32, op: u8, eq: &str, whole: (u32, u32), l: (u32, Tv), r: (u32, Tv)) -> Tv {
        let (mut lt, mut rt) = (self.res(l.1), self.res(r.1));
        let cmp = op >= CMP;
        if lt >= STRUCT || rt >= STRUCT {
            match self.big_operands(id, op, eq, whole, (l.0, lt), (r.0, rt)) { Ok((a, b)) => (lt, rt) = (a, b), Err(t) => return t }
        }
        let (shift, bits) = (op == 8 || op == 9, (5..=7).contains(&op));
        if lt == ERR || rt == ERR { return if cmp { BOOL } else { ERR } }
        let fine = |c: &Self, t: Tv| c.is_int(t) || t == BOOL && (cmp || bits) || t == CHAR && cmp || c.is_float(t) && !bits && !shift;
        if self.is_unknown(lt) || lt == NEVER {
            // Whatever type x turns out to have, `x == x` works. Only
            // unreachable code can get here without an error.
            if cmp && lt == rt && lt != NEVER { return BOOL }
            self.unknown_type(l.0);
            return ERR;
        }
        if self.is_unknown(rt) || rt == NEVER {
            // `x == return` works, because only one type compares with x's.
            if cmp && lt != UNIT && lt < PRIMS {
                if rt != NEVER { self.unify(rt, lt); }
                return BOOL;
            }
            self.unknown_type(r.0);
            return ERR;
        }
        if !fine(self, lt) || !fine(self, rt) && (shift || lt == rt) {
            if cmp && lt == UNIT && rt == UNIT {
                self.report("unsupported", whole, "comparing `()` values is not supported".into(), None);
                return ERR;
            }
            let op = format!("{}{eq}", OPS[op as usize]);
            self.bad_operator(&op, whole, if fine(self, lt) { rt } else { lt });
            return ERR;
        }
        if shift { return lt }
        if !self.unify(rt, lt) {
            // In `2 * x` the number is what to change.
            if self.is_float(rt) && self.is_int_var(lt) && self.plain_number(self.node(l.0)) {
                self.mismatch(l.0, lt, rt, true);
            } else {
                self.mismatch(r.0, rt, lt, true);
            }
            return if cmp { BOOL } else { ERR };
        }
        if cmp { BOOL } else { lt }
    }

    /// An operator on structs, arrays, vectors, text or references. Ok(their types) if
    /// the operands, or what they refer to, are numbers and the like.
    #[inline(never)]
    fn big_operands(&mut self, id: u32, op: u8, eq: &str, whole: (u32, u32), l: (u32, Tv), r: (u32, Tv)) -> Result<(Tv, Tv), Tv> {
        let (mut lt, mut rt) = (l.1, r.1);
        let err = Err(if op >= CMP { BOOL } else { ERR });
        if lt == ERR || rt == ERR { return err }
        // rustc takes a right side that never finishes if only one type could stand there.
        if rt == NEVER {
            let kind = match op {
                0 if lt == STRING => K::Concat,
                _ if op <= CMP + 1 && op >= CMP && self.tt.as_struct(lt).is_some() && self.tt.is_eq(&self.c.vars, lt) => K::Same,
                _ if lt == STRING && op > CMP + 1 => K::Same,
                _ => { self.unknown_type(r.0); return err }
            };
            if eq.is_empty() { self.p.nodes[id as usize].kind = kind }
            (self.heavy, self.c.needs_flow) = (true, true);
            return Err(if op >= CMP { BOOL } else { STRING });
        }
        for (node, t) in [l, r] { if self.is_unknown(t) || t == NEVER { self.unknown_type(node); return err } }
        if op >= CMP { return self.comparison(id, op, whole, l, r).map_err(|()| BOOL) }
        if lt == STRING && op == 0 {
            // `s + &t` and `s += &t`
            if eq.is_empty() { self.p.nodes[id as usize].kind = K::Concat }
            self.heavy = true;
            self.c.needs_flow = true;
            self.text_operand(r.0, rt);
            return Err(STRING);
        }
        if eq.is_empty() && op == 0 && (self.is_text(lt) || lt == CHAR && self.is_text(rt)) {
            let n = self.node(l.0);
            let s = if n.kind == K::Ref && self.res(self.c.tys[n.a as usize]) == STRING { format!("{}.clone()", self.text(self.span(n.a))) } else {
                format!("{}.to_string()", self.text((n.start, n.end)))
            };
            let fix = Fix { description: "make a `String` of the left side".into(), start: n.start, end: n.end, replacement: s };
            let m = format!("`+` cannot be applied to `{}`; the left side must be a `String`, as in `a.to_string() + b`", self.show(lt));
            self.report("bad-operator", whole, m, (self.is_operand(n) || n.kind == K::Ref).then_some(fix));
            return Err(ERR);
        }
        // Arithmetic looks through a `&` to a number.
        for (side, t) in [(0, &mut lt), (1, &mut rt)] {
            if side == 0 && !eq.is_empty() { continue }
            if let Some(d) = self.tt.get(*t) && d.kind == Kind::Ref && self.res(d.elem) < STRUCT { *t = self.res(d.elem) }
        }
        if lt < STRUCT && rt < STRUCT { return Ok((lt, rt)) }
        let (node, t) = if lt >= STRUCT { (l.0, lt) } else { (r.0, rt) };
        let star = self.star(node, t);
        self.bad_operand(&format!("{}{eq}", OPS[op as usize]), whole, t, star);
        err
    }

    /// Is it text of any kind, or a reference to some?
    fn is_text(&self, t: Tv) -> bool {
        let t = self.behind(t);
        matches!(self.tt.kind(t), Some(Kind::Str | Kind::RefStr | Kind::String))
    }

    /// Require a `&str` as the right side of `+`.
    fn text_operand(&mut self, node: u32, t: Tv) {
        if self.is_text(t) && t != STRING && t != STR { return }
        let n = self.node(node);
        let msg = format!("expected `&str`, found `{}`", self.show(t));
        let fix = match t {
            STRING | STR if n.kind != K::Concat || n.flags & PAREN != 0 => Some(insert(n.start, "&", "borrow it")),
            CHAR => Some(Fix {
                description: "make text of it".into(), start: n.start, end: n.end, replacement: format!("&{}.to_string()", self.text((n.start, n.end))),
            }),
            _ => None,
        };
        self.report("type-mismatch", (n.start, n.end), msg, fix);
    }

    /// What it refers to, and whether that may be changed through it.
    fn pointee(&self, t: Tv) -> Option<(Kind, Tv)> {
        if t == REF_STR { return Some((Kind::Ref, STR)) }
        self.tt.get(t).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)).map(|d| (d.kind, self.res(d.elem)))
    }

    /// `==` and the like on what are not two plain values. Ok(types) if they are
    /// numbers behind references.
    fn comparison(&mut self, id: u32, op: u8, whole: (u32, u32), l: (u32, Tv), r: (u32, Tv)) -> Result<(Tv, Tv), ()> {
        let (mut a, mut b) = (l.1, r.1);
        let order = op >= CMP + 2;
        while let (Some((x, s)), Some((y, t))) = (self.pointee(a), self.pointee(b)) {
            if order && x != y {
                self.report("type-mismatch", whole, "`&` and `&mut` references cannot be ordered; compare `*a` with `*b`".into(), None);
                return Err(());
            }
            (a, b) = (s, t);
        }
        if b == NEVER { self.unknown_type(r.0); return Err(()) }
        if a < STRUCT && b < STRUCT { return Ok((a, b)) }
        let text = self.is_text(a) && self.is_text(b);
        if if order { text && a == b } else { self.equates(a, b, r.0) } {
            for t in [a, b] {
                let count = self.p.diags.len();
                self.equal(whole, self.behind(t));
                if self.p.diags.len() > count { return Err(()) }
            }
            self.p.nodes[id as usize].kind = K::Same;
            self.compares(l, r);
            return Err(());
        }
        self.not_equatable(op, whole, l, r, (a, b));
        Err(())
    }

    /// Say why two values cannot be compared. `a` and `b` are their types without the
    /// references that both have.
    #[cold]
    fn not_equatable(&mut self, op: u8, whole: (u32, u32), l: (u32, Tv), r: (u32, Tv), (a, b): (Tv, Tv)) {
        let told = |c: &Self, node| { let at = c.span(node); c.p.diags.iter().any(|d| (d.start, d.end) == at) };
        if told(self, l.0) || told(self, r.0) { return }
        let order = op >= CMP + 2;
        // One reference too many or too few?
        let (one, other) = (self.tt.is_ref(a), self.tt.is_ref(b));
        let (x, y) = (self.behind(a), self.behind(b));
        if one != other && !(order && x >= STRUCT) && self.equates(x, y, r.0) {
            let (node, t) = if one { (l.0, x) } else { (r.0, y) };
            let n = self.node(node);
            let msg = format!("cannot compare `{}` with `{}`", self.show(l.1), self.show(r.1));
            let fix = if n.kind == K::Ref {
                Some(Fix { description: "compare the value itself".into(), start: n.start, end: self.node(n.a).start, replacement: String::new() })
            } else {
                (n.kind == K::Path && !self.tt.is_unsized(t)).then(|| insert(n.start, "*", "compare what it refers to"))
            };
            return self.report("type-mismatch", whole, msg, fix);
        }
        // `c == "a"` for a char
        let (c, s) = if a == CHAR { (a, r.0) } else { (b, l.0) };
        if c == CHAR && self.node(s).kind == K::Str { return self.mismatch(s, REF_STR, CHAR, false) }
        if order && (a == b || a >= STRUCT && !self.is_text(a) && self.equates(a, b, r.0)) {
            let m = format!("ordering `{}` with `{}` is not supported; compare their parts", self.show(a), OPS[op as usize]);
            // Rust has it for what cannot be a struct of ours.
            return self.report(if self.tt.as_struct(a).is_some() { "bad-operator" } else { "unsupported" }, whole, m, None);
        }
        if b == CHAR && self.is_text(a) && self.node(r.0).kind == K::Char { return self.mismatch(r.0, CHAR, REF_STR, false) }
        if a < STRUCT || b < STRUCT { return self.mismatch(r.0, r.1, l.1, false) }
        let mut m = format!("cannot compare `{}` with `{}`", self.show(l.1), self.show(r.1));
        if order && self.is_text(a) && self.is_text(b) { m.push_str("; to order texts, both sides must have the same type, so write `.as_str()` after a `String`") }
        self.report("type-mismatch", whole, m, None);
    }

    /// Does `==` accept these two types? They are not both references. Rust has it for
    /// text of all kinds and for lists of elements that can be compared, but not for
    /// every combination of references to them.
    fn equates(&mut self, a: Tv, b: Tv, node: u32) -> bool {
        let (a, b) = (self.res(a), self.res(b));
        if a == ERR || b == ERR { return true }
        let (Some(x), Some(y)) = (self.tt.get(a), self.tt.get(b)) else {
            // A number on the left settles what is on the right, because it can be compared
            // with nothing else.
            if self.is_unknown(a) && !self.is_unknown(b) || self.is_unknown(b) && a >= STRUCT && !self.is_unknown(a) {
                self.report("unknown-type", self.span(node), "the type of the elements cannot be told here; to test for nothing, use `.is_empty()`".into(), None);
                return false;
            }
            return self.unify(a, b);
        };
        if x.kind >= Kind::Fault || y.kind >= Kind::Fault { return self.unify(a, b) }
        // What a reference on one side only leads to.
        let ref_to = |c: &Self, d: Def, t: Tv| if t == REF_STR { Some(STR) } else if matches!(d.kind, Kind::Ref | Kind::RefMut) { Some(c.res(d.elem)) } else { None };
        let is_str = |k: Kind| matches!(k, Kind::Str | Kind::String);
        if is_str(x.kind) || is_str(y.kind) || a == REF_STR || b == REF_STR {
            let text = |c: &Self, t: Tv, d: Def| is_str(d.kind) || d.kind != Kind::RefMut && ref_to(c, d, t) == Some(STR);
            if !text(self, a, x) || !text(self, b, y) { return false }
            // `&str` goes with `String`, but not with `str`.
            return is_str(x.kind) && is_str(y.kind) || ref_to(self, x, a).is_some() == ref_to(self, y, b).is_some() || a == STRING || b == STRING;
        }
        let (to_x, to_y) = (ref_to(self, x, a), ref_to(self, y, b));
        let (x, y) = match (to_x, to_y) {
            (None, None) => (x, y),
            (Some(x), None) if self.tt.kind(x) == Some(Kind::Slice) && matches!(y.kind, Kind::Vec | Kind::Array) => (self.tt.get(x).unwrap_or(y), y),
            (None, Some(y)) if self.tt.kind(y) == Some(Kind::Slice) && matches!(x.kind, Kind::Vec | Kind::Array) => (x, self.tt.get(y).unwrap_or(x)),
            (None, Some(z)) if self.tt.kind(z) == Some(Kind::Array) && x.kind == Kind::Vec && y.kind == Kind::Ref => (x, self.tt.get(z).unwrap_or(x)),
            _ => return false,
        };
        if x.kind == Kind::Array && (y.kind == Kind::Vec || y.kind == Kind::Array && x.len != y.len) { return false }
        self.equates(x.elem, y.elem, node)
    }

    /// Require that values of this type can be compared.
    fn equal(&mut self, at: (u32, u32), t: Tv) {
        if self.is_open(t) { return self.waits.push((Wait::Equal, at, t)) }
        if self.tt.is_eq(&self.c.vars, t) { return }
        self.not_comparable(at, self.blame(t, |tt, v, t| tt.is_eq(v, t)));
    }
    #[cold]
    fn not_comparable(&mut self, at: (u32, u32), t: Tv) {
        let m = format!("`{}` cannot be compared, because it does not derive `PartialEq`", self.show(t));
        self.report("bad-operator", at, m, None);
    }

    /// Note that two values are compared that are not numbers.
    fn compares(&mut self, l: (u32, Tv), r: (u32, Tv)) {
        self.c.needs_flow |= self.p.nodes[r.0 as usize].flags & ASG != 0;
        let (a, b) = (self.behind(l.1), self.behind(r.1));
        // Two arrays may stay in locals, but an array and a slice may not.
        if self.tt.kind(a) != self.tt.kind(b) { self.needs_address(l.0); self.needs_address(r.0) }
        // `lower` compares only these without a branch.
        let long = |c: &Self, t: Tv| c.is_open(t) || !c.tt.is_flat(&c.c.vars, t) || c.tt.layout(&c.c.vars, t).scalars > crate::lower::SHORT;
        self.heavy |= long(self, a) || long(self, b);
    }

    fn logic(&mut self, id: u32) -> Tv {
        let n = self.node(id);
        let t = self.expr(n.a, Exp::Has(BOOL));
        self.coerce(n.a, t, BOOL);
        // The right side may never run.
        let diverges = self.diverges;
        let t = self.expr(n.b, Exp::Has(BOOL));
        self.coerce(n.b, t, BOOL);
        self.diverges = diverges;
        BOOL
    }

    fn cast(&mut self, id: u32, n: Node) -> Tv {
        if n.op == ERR_TY {
            self.expr(n.a, Exp::None);
            return ERR;
        }
        let to = n.op as Tv;
        let from = self.expr(n.a, Exp::Cast(to));
        let from = self.res(from);
        // Only a u8 becomes a char, and what a number is may show later.
        let wait = to == CHAR && self.is_int_var(from);
        let of = self.node(n.a);
        if of.kind == K::Variant && is_int_ty(to) && let Some(s) = self.tt.as_struct(from) && s.count == 0 {
            let bits = mask(to, self.tt.variants_of(s)[of.c as usize].number);
            self.set_constant(id, bits);
            return to;
        }
        // The numbers of an enum may need a choice.
        self.heavy |= from >= STRUCT;
        if self.is_unknown(from) || wait { self.casts.push(id) } else { self.cast_types(id, from, to) }
        to
    }

    fn cast_types(&mut self, id: u32, from: Tv, to: Tv) {
        if from == ERR || from == NEVER || from == to { return }
        let number = self.is_int(from) || self.is_float(from);
        if is_int_ty(to) && (number || from == BOOL || from == CHAR) || to == F64 && number { return }
        if to == CHAR && from == U8 { return }
        if let Some(s) = self.tt.as_struct(from) && s.variants.is_some() && s.count == 0 && is_int_ty(to) { return }
        let n = self.node(id);
        if let Some(star) = self.star(n.a, from) {
            let m = format!("`{}` cannot be converted to `{}` with `as`", self.show(from), self.show(to));
            return self.report("bad-cast", (n.start, n.end), m, Some(star));
        }
        let zero = if self.is_float(from) { "0.0" } else { "0" };
        let mut fix = None;
        if to == BOOL && number {
            let a = self.node(n.a);
            let mut s = self.text((a.start, a.end));
            if a.kind == K::Block || a.kind == K::If { s = format!("({s})") }
            fix = Some(Fix { description: "compare with zero".into(), start: n.start, end: n.end, replacement: format!("({s} != {zero})") });
        }
        let from = if self.is_int_var(from) { I32 } else { from };
        let mut msg = format!("`{}` cannot be converted to `{}` with `as`", self.show(from), self.show(to));
        if to == CHAR && from < STRUCT { msg.push_str("; only a `u8` can, so write `as u8 as char` if it is below 256") }
        self.report("bad-cast", (n.start, n.end), msg, fix);
    }

    // -------------------------------------------- Places

    /// The variable that a place is part of, unless it is reached through an address.
    fn root(&self, mut id: u32) -> Option<u32> {
        loop {
            let n = &self.p.nodes[id as usize];
            if n.kind == K::Field && self.tt.is_ref(self.res(self.c.tys[id as usize])) { return None }
            match n.kind {
                K::Field | K::Deref => id = n.a,
                K::Index | K::Part if self.tt.kind(self.res(self.c.tys[n.a as usize])) == Some(Kind::Array) => id = n.a,
                K::Path if n.c != NONE => {
                    let is_ref = self.tt.is_ref(self.res(self.c.decls[n.c as usize].ty));
                    return (!is_ref).then_some(n.c);
                }
                _ => return None,
            }
        }
    }
    /// The address of this place will be used. Vectors and text are given one only
    /// where it is needed, so that they can stay in locals.
    fn needs_address(&mut self, id: u32) {
        if matches!(self.tt.kind(self.res(self.c.tys[id as usize])), Some(Kind::Vec | Kind::String | Kind::RefStr)) { return }
        self.fix_address(id);
    }
    /// The same for one that is used after the current expression.
    fn fix_address(&mut self, id: u32) { if let Some(d) = self.root(id) { self.c.decls[d as usize].mem = true } }

    /// The type behind a reference, or the type itself.
    fn behind(&self, t: Tv) -> Tv {
        match self.tt.get(t) { Some(Def { kind: Kind::Ref | Kind::RefMut, elem, .. }) => self.res(elem), _ => t }
    }

    fn deref(&mut self, n: Node) -> Tv {
        let t = self.any(n.a, Exp::None);
        let t = self.res(t);
        if self.tt.is_ref(t) {
            let t = self.behind(t);
            self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t);
            return t;
        }
        if t == REF_STR { return STR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        if t == STRING || self.tt.kind(t) == Some(Kind::Vec) {
            let m = format!("`*` on a `{}` is not supported; use `.as_str()`, `.as_slice()` or `[..]`", self.show(t));
            self.report("unsupported", (n.start, n.end), m, None);
        } else if t != ERR {
            let fix = Fix { description: "remove `*`".into(), start: n.start, end: n.start + 1, replacement: String::new() };
            let msg = format!("`*` cannot be applied to `{}`, which is not a reference", self.show(t));
            self.report("bad-operator", (n.start, n.end), msg, (n.flags & PAREN == 0).then_some(fix));
        }
        ERR
    }

    /// `&x` or `&mut x`.
    fn reference(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.c.needs_flow = true;
        let brief = std::mem::replace(&mut self.brief, NONE) == id;
        let place = matches!(self.node(n.a).kind, K::Path | K::Field | K::Index | K::Deref);
        let to = match exp { Exp::Has(w) => self.pointee(self.res(w)).map(|p| p.1), _ => None };
        let exp = match to.map(|t| (t, self.tt.get(t))) {
            Some((_, Some(Def { kind: Kind::Slice, elem, .. }))) => if place { Exp::None } else { Exp::Elem(elem) },
            Some((t, _)) if t != STR => Exp::Has(t),
            _ => Exp::None,
        };
        let t = self.any(n.a, exp);
        let t = self.res(t);
        if t == ERR { return ERR }
        let inner = self.node(n.a);
        if self.tt.is_ref(t) {
            let fix = Fix { description: "use it as it is".into(), start: n.start, end: inner.start, replacement: String::new() };
            let m = format!("`{}` is already a reference; leave out the `&`", self.text((inner.start, inner.end)));
            self.report("unsupported", (n.start, n.end), m, Some(fix));
            return ERR;
        }
        if t == STR {
            if n.op != 0 { self.report("unsupported", (n.start, n.end), "`&mut str` is not supported; use `&mut String`".into(), None); return ERR }
            return REF_STR;
        }
        if n.op & PASS_MUT != 0 { self.changed((n.start, n.end), t) }
        // What refers to a list or text leads straight to its memory, not to the variable.
        let direct = to.is_some_and(|t| self.tt.is_unsized(t)) && !matches!(self.tt.kind(t), Some(Kind::Array));
        if !brief && !direct { self.fix_address(n.a) }
        self.tt.def(if n.op & PASS_MUT != 0 { Kind::RefMut } else { Kind::Ref }, t, 0)
    }

    /// Through a `&mut` to something with references in it, others could be put there, which
    /// `flow` does not follow. It makes sure that texts in it last for ever.
    fn changed(&mut self, at: (u32, u32), t: Tv) {
        if self.is_open(t) { return self.waits.push((Wait::Changed, at, t)) }
        if !self.tt.refers(&self.c.vars, t) { return }
        self.report("unsupported", at, format!("a `&mut` to a `{}` is not supported, because there are references in it", self.show(t)), None);
    }

    /// `v[a..b]`, which has no size.
    fn slice_part(&mut self, n: Node) -> Tv {
        self.c.needs_flow = true;
        let t = self.any(n.a, Exp::None);
        for e in [n.b, n.c] {
            if e == NONE { continue }
            let t = self.expr(e, Exp::Has(USIZE));
            self.coerce(e, t, USIZE);
        }
        let t = self.behind(self.res(t));
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        match self.tt.get(t) {
            Some(Def { kind: Kind::Str | Kind::String | Kind::RefStr, .. }) => STR,
            Some(Def { kind: Kind::Array | Kind::Slice | Kind::Vec, elem, .. }) => {
                self.needs_address(n.a);
                self.tt.def(Kind::Slice, elem, 0)
            }
            _ => {
                let m = format!("`{}` has no parts that a range could name", self.show(t));
                self.report("bad-operator", (n.start, n.end), m, None);
                ERR
            }
        }
    }

    fn field(&mut self, id: u32, n: Node) -> Tv {
        let t = self.any(n.a, Exp::None);
        let t = self.behind(self.res(t));
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        let name = self.p.src(n.b, n.c);
        let parts = self.tt.parts(t, Kind::Tuple);
        if !parts.is_empty() {
            let i = std::str::from_utf8(name).ok().filter(|s| *s == "0" || !s.starts_with('0')).and_then(|s| s.parse::<usize>().ok()).filter(|i| *i < parts.len());
            let Some(i) = i else {
                let m = format!("`{}` has no part `{}`; they are numbered from `.0` to `.{}`", self.show(t), self.text((n.b, n.c)), parts.len() - 1);
                self.report("unknown-field", (n.b, n.c), m, None);
                return ERR;
            };
            let t = self.res(parts[i]);
            self.p.nodes[id as usize].b = i as u32;
            self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t);
            return t;
        }
        let Some(s) = self.tt.as_struct(t).filter(|s| s.variants.is_none()) else {
            let m = if t < DEF && t >= STRUCT { format!("`{}` is an enum, and which fields there are depends on the variant; use `match`", self.show(t)) } else { format!("`{}` has no fields", self.show(t)) };
            let groups = self.groups(t);
            let method = builtin::METHODS.iter().any(|m| m.on & groups != 0 && m.args.is_empty() && m.name.as_bytes() == name);
            self.report("unknown-field", (n.b, n.c), m, method.then(|| insert(n.c, "()", "call the method")));
            return ERR;
        };
        let Some(i) = self.tt.fields_of(s).iter().position(|f| f.name.as_bytes() == name) else {
            self.no_field(t, (n.b, n.c));
            return ERR;
        };
        let t = self.tt.fields_of(s)[i].ty;
        self.p.nodes[id as usize].b = i as u32;
        self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t);
        t
    }

    #[cold]
    fn no_field(&mut self, t: Tv, at: (u32, u32)) {
        let name = self.p.src(at.0, at.1);
        let owner = self.show(t);
        if let Some((_, Sig::Fn(f))) = self.member(t, name) && f.has_self {
            let fix = (f.params.len() == 1).then(|| insert(at.1, "()", "call it"));
            self.report("unknown-field", at, format!("`{}` is a method of `{owner}`; call it with `()`", self.text(at)), fix);
            return;
        }
        let near = self.tt.as_struct(t).and_then(|s| suggest(name, self.tt.fields_of(s).iter().map(|f| f.name.as_bytes())));
        self.report("unknown-field", at, format!("`{owner}` has no field `{}`", self.text(at)), near.map(|s| use_instead(at, s)));
    }

    fn index(&mut self, n: Node) -> Tv {
        let base = self.any(n.a, Exp::None);
        let i = self.expr(n.b, Exp::None);
        let (t, i) = (self.behind(self.res(base)), self.res(i));
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        if self.is_text(t) {
            let m = "text cannot be indexed by a number, because characters have different lengths; use `.as_bytes()[i]`, or a range such as `[a..b]`";
            self.report("bad-operator", (n.start, n.end), m.into(), None);
            return ERR;
        }
        let Some(d) = self.tt.get(t) else {
            let m = format!("`{}` cannot be indexed", self.show(t));
            self.report("bad-operator", (n.start, n.end), m, None);
            return ERR;
        };
        if i == NEVER || self.is_unknown(i) {
            self.unknown_type(n.b);
        } else if !self.unify(i, USIZE) {
            self.mismatch(n.b, i, USIZE, false);
        }
        let by = self.node(n.b);
        let fixed = matches!(by.kind, K::Lit | K::Const);
        if !fixed { self.needs_address(n.a) }
        // In `a[i][j]`, `j` must not change `a`.
        self.c.needs_flow |= by.flags & ASG != 0;
        let t = self.res(d.elem);
        self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t);
        t
    }

    // -------------------------------------------- Struct and array values

    fn literal(&mut self, id: u32, n: Node) -> Tv {
        let name = self.name_before(n.a + NAME as u32);
        let at = (name[2], name[3]);
        let (t, way, from, count) = self.braces_of(name);
        self.p.nodes[id as usize].c = way;
        let first = n.a + NAME as u32;
        let mut seen = vec![false; count as usize];
        for i in 0..n.b {
            let at = (first + i * 4) as usize;
            let [fs, fe, _, value] = [0, 1, 2, 3].map(|k| self.p.extra[at + k]);
            let mut want = Exp::None;
            if let Some(k) = self.field_number(t, (fs, fe), from, count) {
                want = Exp::Has(self.part_type(t, from + k));
                self.p.extra[at + 2] = from + k;
                if std::mem::replace(&mut seen[k as usize], true) {
                    self.report("duplicate-name", (fs, fe), format!("field `{}` is given twice", self.text((fs, fe))), None);
                }
            } else if t != ERR {
                self.no_field(t, (fs, fe));
            }
            let v = self.expr(value, want);
            if let Exp::Has(w) = want { self.coerce(value, v, w); }
        }
        if let Some(st) = self.tt.as_struct(t) && seen.contains(&false) {
            let fields = &self.tt.fields_of(st)[from as usize..];
            let missing: Vec<String> = fields.iter().zip(&seen).filter(|f| !f.1).map(|f| format!("`{}`", f.0.name)).collect();
            // A misspelt field is already reported.
            if n.b as usize <= seen.iter().filter(|s| **s).count() {
                self.report("missing-field", at, format!("missing {} of `{}`", missing.join(", "), if way == NONE { self.show(t) } else { self.text(at) }), None);
            }
        }
        t
    }

    /// The type of the elements that the context wants.
    fn wanted_elem(&self, exp: Exp, kind: Kind) -> Option<Tv> {
        match exp {
            Exp::Elem(t) if kind == Kind::Array => Some(t),
            Exp::Has(t) => self.tt.get(self.res(t)).filter(|d| d.kind == kind).map(|d| d.elem),
            _ => None,
        }
    }

    fn array(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.arrays.push(id);
        let kind = if n.op == VEC { Kind::Vec } else { Kind::Array };
        let elem = match self.wanted_elem(exp, kind) { Some(t) => t, None => self.new_var(ANY) };
        for i in n.a..n.a + n.b {
            let e = self.p.extra[i as usize];
            let t = self.expr(e, Exp::Has(elem));
            self.coerce(e, t, elem);
        }
        self.heavy |= n.op == VEC;
        self.tt.def(kind, elem, if n.op == VEC { 0 } else { n.b as u64 })
    }

    fn repeat(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.arrays.push(id);
        let kind = if n.op == VEC { Kind::Vec } else { Kind::Array };
        let elem = match self.wanted_elem(exp, kind) { Some(t) => t, None => self.new_var(ANY) };
        let len = if n.op == VEC { None } else { self.repeat_count(n.b) };
        let t = self.expr(n.a, Exp::Has(elem));
        self.coerce(n.a, t, elem);
        let t = self.res(elem);
        if n.op == VEC {
            let c = self.expr(n.b, Exp::Has(USIZE));
            self.coerce(n.b, c, USIZE);
            self.cloned(self.span(n.a), t);
            return self.tt.def(kind, elem, 0);
        }
        self.copied(self.span(n.a), t);
        match len { Some(len) => self.tt.def(kind, elem, len), None => ERR }
    }

    fn cloned(&mut self, at: (u32, u32), t: Tv) {
        if self.is_open(t) { return self.waits.push((Wait::Clone, at, t)) }
        if self.tt.is_clone(&self.c.vars, t) { return }
        let m = format!("`vec![value; count]` clones the value, but `{}` does not derive `Clone`", self.show(t));
        self.report("not-clone", at, m, None);
    }
    fn copied(&mut self, at: (u32, u32), t: Tv) {
        if self.is_open(t) { return self.waits.push((Wait::Copy, at, t)) }
        if self.tt.is_copy(&self.c.vars, t) { return }
        let m = format!("`[value; count]` copies the value, but `{}` does not derive `Copy`", self.show(t));
        self.report("not-copy", at, m, None);
    }

    /// Check and evaluate the count in `[v; count]`, which sees no variables.
    fn repeat_count(&mut self, id: u32) -> Option<u64> {
        let n = self.node(id);
        if n.kind == K::Lit && n.op == NO_TY {
            self.c.tys[id as usize] = USIZE;
            return Some(n.a as u64 | (n.b as u64) << 32);
        }
        let (scope, loops) = (std::mem::take(&mut self.scope), std::mem::take(&mut self.loops));
        let outer = (std::mem::replace(&mut self.is_const, true), self.diverges);
        let before = self.p.diags.len();
        let t = self.expr(id, Exp::Has(USIZE));
        self.coerce(id, t, USIZE);
        (self.is_const, self.diverges) = outer;
        (self.scope, self.loops) = (scope, loops);
        if self.p.diags.len() > before {
            // Name the likely mistake.
            let hidden = |d: &pon_ir::Diag| d.code == "unknown-variable" && self.scope.iter().any(|&v| {
                let v = &self.c.decls[v as usize];
                self.p.src(v.start, v.end) == self.p.src(d.start, d.end)
            });
            if let Some(i) = (before..self.p.diags.len()).find(|&i| hidden(&self.p.diags[i])) {
                let d = &mut self.p.diags[i];
                (d.code, d.fix) = ("not-constant", None);
                d.message = "the length of an array must be a constant, not a variable".into();
            }
            return None;
        }
        if self.c.tys[id as usize] == ERR { return None }
        match consts::eval(self.p, &self.c, id) {
            Ok(v) => Some(v),
            Err((code, at, msg)) => { self.report(code, at, msg, None); None }
        }
    }

    // -------------------------------------------- Calls

    fn method(&mut self, id: u32, n: Node) -> Tv {
        let [_, _, s, e, _] = self.name_before(n.b);
        let (name, at) = (self.p.src(s, e), (s, e));
        if let Some((text, op)) = self.of_chars(n) {
            let t = self.any(text, Exp::None);
            let t = self.behind(self.res(t));
            if self.is_text(t) {
                let node = &mut self.p.nodes[id as usize];
                (node.a, node.op) = (text, op);
                return self.builtin_call(id, Node { a: text, ..n }, t, op, at);
            }
        }
        let t = self.any(n.a, Exp::None);
        let whole = self.res(t);
        let t = self.behind(whole);
        if t == NEVER || self.is_unknown(t) {
            self.unknown_type(n.a);
        } else if let Some((sym, Sig::Fn(f))) = self.member(t, name) && f.has_self {
            return self.user_method(id, n, t, (sym, f));
        } else if let Some(op) = self.builtin(n, whole, t, name, at) {
            self.p.nodes[id as usize].op = op;
            return self.builtin_call(id, n, t, op, at);
        }
        for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
        ERR
    }

    /// The groups of methods that a type has.
    fn groups(&self, t: Tv) -> u16 {
        match self.tt.kind(t) {
            Some(Kind::Vec) => builtin::VEC | SLICE,
            Some(Kind::Array | Kind::Slice) => SLICE,
            Some(Kind::String) => builtin::STRING | TEXT,
            Some(Kind::Str | Kind::RefStr) => TEXT,
            Some(Kind::Option) => builtin::OPTION,
            Some(Kind::Result) => builtin::RESULT,
            Some(Kind::Tuple) => builtin::TUPLE,
            Some(Kind::Fault) => builtin::FAULTY,
            Some(_) => 0,
            None if t == U8 => builtin::BYTE | builtin::INT,
            None if self.is_int(t) => builtin::INT,
            None if self.is_float(t) => builtin::FLOAT,
            None if t == BOOL => builtin::BOOL,
            None if t == CHAR => builtin::CHAR,
            None => 0,
        }
    }

    /// The arguments and result of a built-in method.
    fn builtin_call(&mut self, id: u32, n: Node, t: Tv, op: u8, at: (u32, u32)) -> Tv {
        let m = &builtin::METHODS[op as usize];
        if self.groups(t) & builtin::HOLDER != 0 { return self.holder_call(id, n, t, op, at) }
        let list = m.on & (builtin::VEC | SLICE) != 0 && op != CLONE;
        let elem = if list { self.tt.get(t).map_or(ERR, |d| self.res(d.elem)) } else { ERR };
        if t >= STRUCT { self.c.needs_flow |= t != REF_STR }
        // An array must be in memory where it is treated as a slice.
        if list && op != builtin::LEN && op != builtin::IS_EMPTY { self.needs_address(n.a) }
        let long = m.on & (builtin::VEC | builtin::STRING | TEXT | SLICE) != 0 && !matches!(op, builtin::LEN | builtin::IS_EMPTY | CLONE);
        self.heavy |= long || op > builtin::IS_ALPHANUMERIC || op == builtin::TO_DIGIT || op == CLONE && !self.tt.is_copy(&self.c.vars, t);
        if m.args.len() != n.c as usize { self.wrong_count(at, m.args.len(), n.c) }
        for i in 0..n.c as usize {
            let a = self.p.extra[n.b as usize + i];
            let Some(&arg) = m.args.get(i) else { self.any(a, Exp::None); continue };
            let want = match arg {
                Arg::Usize => USIZE,
                Arg::U32 => U32,
                Arg::Place | Arg::Range => { self.place_argument(a, arg == Arg::Range); continue }
                Arg::Char => CHAR,
                Arg::Elem => elem,
                Arg::Same => t,
                Arg::ElemRef => self.tt.def(Kind::Ref, elem, 0),
                Arg::Text => REF_STR,
                Arg::Slice => { let s = self.tt.def(Kind::Slice, elem, 0); self.tt.def(Kind::Ref, s, 0) }
                Arg::Vec => self.tt.def(Kind::RefMut, t, 0),
                Arg::Pattern => { self.pattern(a); continue }
                Arg::Any | Arg::AnyOption => ERR,
            };
            if arg == Arg::Text || want >= DEF && self.tt.is_ref(want) { self.argument(a, want); continue }
            let v = self.expr(a, Exp::Has(want));
            self.coerce(a, v, want);
        }
        let elem = self.res(elem);
        self.require(op, at, if op == CLONE { t } else { elem });
        match m.gives {
            Gives::String if op == CONCAT && self.is_open(elem) => {
                let result = self.new_var(ANY);
                self.joins.push((id, elem, result));
                self.owning = true;
                result
            }
            Gives::Unit => UNIT, Gives::Usize => USIZE, Gives::Bool => BOOL, Gives::String => STRING, Gives::Elem => elem,
            Gives::Same => t,
            Gives::Vec => self.tt.def(Kind::Vec, elem, 0),
            Gives::Text => REF_STR,
            Gives::Slice => { let s = self.tt.def(Kind::Slice, elem, 0); self.tt.def(Kind::Ref, s, 0) }
            Gives::Bytes => { let s = self.tt.def(Kind::Slice, U8, 0); self.tt.def(Kind::Ref, s, 0) }
            other => self.given(id, n, other, t, elem),
        }
    }

    /// Report if the built-in method named at `at` needs something of a type that it does
    /// not have: the type of the elements, or of the value itself for `clone`.
    fn require(&mut self, op: u8, at: (u32, u32), t: Tv) {
        let m = &builtin::METHODS[op as usize];
        if m.needs == Needs::Nothing { return }
        if self.is_open(t) { return self.waits.push((Wait::Method(op), at, t)) }
        let (lacks, what) = match m.needs {
            Needs::Clone if !self.tt.is_clone(&self.c.vars, t) => ("not-clone", "it does not derive `Clone`"),
            Needs::Copy if !self.tt.is_copy(&self.c.vars, t) => ("not-copy", "it does not derive `Copy`"),
            Needs::Equal if !self.tt.is_eq(&self.c.vars, t) => ("bad-operator", "it does not derive `PartialEq`"),
            Needs::Order if !(self.is_int(t) || matches!(t, BOOL | CHAR | STRING | REF_STR)) => ("unsupported", "only integers, bool, char and text can be sorted"),
            Needs::Text if !matches!(t, STRING | REF_STR) => ("unsupported", "it is not text"),
            Needs::Default if !self.tt.is_default(&self.c.vars, t) => ("not-default", "there is no default value of it"),
            Needs::Show | Needs::ShowError if !self.tt.is_debug(&self.c.vars, t) => ("not-printable", "it does not derive `Debug`, and a failure prints it"),
            Needs::NoRef if self.tt.is_ref(t) => ("unsupported", "references to references are not supported"),
            _ => return,
        };
        let part = if op == CLONE { self.blame(t, |tt, v, t| tt.is_clone(v, t)) } else { t };
        if part == ERR { return }
        let of = if m.on & builtin::HOLDER != 0 { "with values" } else { "on elements" };
        let msg = format!("`{}` cannot be used {of} of type `{}`, because {what}", m.name, self.show(part));
        self.report(lacks, at, msg, None);
    }

    /// A char or text to look for.
    fn pattern(&mut self, a: u32) {
        self.c.needs_flow = true;
        let t = self.any(a, Exp::None);
        let t = self.res(t);
        if t == CHAR || t == ERR { return }
        if t == NEVER || self.is_unknown(t) { return self.unknown_type(a) }
        if self.is_text(t) && t != STRING && t != STR && self.tt.kind(t) != Some(Kind::RefMut) { return }
        let n = self.node(a);
        let fix = if t == STRING || t == STR { Some(insert(n.start, "&", "borrow it")) } else { None };
        let fix = if self.behind(t) == CHAR { Some(insert(n.start, "*", "use what it refers to")) } else { fix };
        self.report("type-mismatch", (n.start, n.end), format!("expected a `char` or a `&str` to look for, found `{}`", self.show(t)), fix);
    }

    #[cold]
    fn wrong_count(&mut self, at: (u32, u32), takes: usize, given: u32) {
        let s = if takes == 1 { "" } else { "s" };
        let msg = format!("`{}` takes {takes} argument{s}, but {given} were given", self.text(at));
        self.report("wrong-argument-count", at, msg, None);
    }

    /// The built-in method `name` of a value of type `t`, which `whole` may be
    /// a reference to. None after reporting that there is none.
    fn builtin(&mut self, n: Node, whole: Tv, t: Tv, name: &[u8], at: (u32, u32)) -> Option<u8> {
        if t == ERR { return None }
        if name == b"clone" && t >= STRUCT && !self.tt.is_unsized(t) && self.tt.is_ref(whole) && !self.tt.is_clone(&self.c.vars, t) {
            let m = format!("`{}` cannot be cloned, so this would only copy the reference; derive `Clone` for it", self.show(t));
            self.report("unknown-method", at, m, None);
            return None;
        }
        if name == b"clone" && self.tt.as_struct(t).is_some_and(|s| s.clone) { return Some(CLONE) }
        let mut op = builtin::find(name, self.groups(t));
        // Unsigned numbers have no `abs`.
        if op == Some(builtin::INT_ABS) && is_int_ty(t) && !limit(t).1 { op = None }
        match op {
            // These are also there for references, and then want one.
            Some(op) if matches!(op, builtin::MIN | builtin::MAX) && self.tt.is_ref(whole) => {
                let n = self.node(n.a);
                let fix = Fix { description: "use the number itself".into(), start: n.start, end: n.end, replacement: format!("(*{})", self.text((n.start, n.end))) };
                self.report("type-mismatch", at, format!("`{}` of a reference compares references; use the number that it refers to", self.text(at)), (n.kind == K::Path).then_some(fix));
                None
            }
            Some(CLONE) if self.tt.is_unsized(t) => {
                let of = if t == STR { ".to_string()` makes a `String" } else { ".to_vec()` makes a `Vec" };
                self.report("unsupported", at, format!("cloning a reference to a part gives only the reference; `{of}`"), None);
                None
            }
            // The reference is `&Self`, so this only copies the `&str`.
            Some(builtin::TO_OWNED) if t == REF_STR && self.tt.kind(whole) == Some(Kind::Ref) => Some(CLONE),
            // Traits of all numbers have these, so the type may still be open; but a decimal has
            // a `min` and `max` of its own.
            Some(op) if is_var(t) && !(matches!(op, CLONE | builtin::TO_STRING) || matches!(op, builtin::MIN | builtin::MAX) && self.is_int_var(t)) => { self.ambiguous_receiver(n.a, at); None }
            // `2.sqrt()`
            None if self.is_int_var(t) && builtin::find(name, builtin::FLOAT | builtin::BYTE).is_some() => { self.ambiguous_receiver(n.a, at); None }
            None => { self.no_method(t, name, at); None }
            op => op,
        }
    }

    #[cold]
    #[inline(never)]
    fn no_method(&mut self, t: Tv, name: &[u8], at: (u32, u32)) {
        let (owner, shown) = (self.show(t), self.text(at));
        if let Some(s) = self.tt.as_struct(t) {
            if self.tt.fields_of(s).iter().any(|f| f.name.as_bytes() == name) {
                return self.report("unknown-method", at, format!("`{shown}` is a field of `{owner}`, not a method; leave out the `()`"), None);
            }
            if self.member(t, name).is_some() {
                let m = format!("`{shown}` does not take `self`; call it as `{owner}::{shown}(..)`");
                return self.report("unknown-method", at, m, None);
            }
            if name == b"clone" {
                return self.report("unknown-method", at, format!("`{owner}` has no method `clone`; add `#[derive(Clone)]` to it"), None);
            }
            let near = suggest(name, self.sigs.members(&owner, false));
            return self.report("unknown-method", at, format!("`{owner}` has no method `{shown}`"), near.map(|s| use_instead(at, s)));
        }
        let groups = self.groups(t);
        if t >= STRUCT {
            if builtin::LOOPED.contains(&&*shown) {
                let m = format!("`.{shown}()` can only say what a `for` goes over, as in `for x in v.iter()`");
                return self.report("unsupported", at, m, None);
            }
            if let Some(why) = builtin::missing(&shown, groups) { return self.report("unsupported", at, format!("`{shown}` {why}"), None) }
        }
        let known = |m: &&builtin::Method| m.on & groups != 0;
        // Methods that Rust has, though they look like a misspelling of another.
        const REAL: [&str; 11] = ["wrapping_shl", "wrapping_shr", "powi", "exp2", "log", "sinh", "cosh", "tanh", "asin", "acos", "atan"];
        let real = REAL.contains(&&*shown) || self.is_int(t) && shown == "abs";
        let near = if real { None } else if groups != 0 && t >= STRUCT && matches!(name, b"length" | b"size" | b"count") { Some("len".into()) } else { suggest(name, builtin::METHODS.iter().filter(known).map(|m| m.name.as_bytes())) };
        let has: Vec<&str> = builtin::METHODS.iter().filter(known).map(|m| m.name).collect();
        let list = if has.is_empty() { String::new() } else { format!("; there are {}", has.join(", ")) };
        // Rust may have it.
        let elsewhere = builtin::METHODS.iter().any(|m| m.name == shown);
        let code = if near.is_some() || !real && (has.is_empty() || elsewhere) { "unknown-method" } else { "unsupported" };
        self.report(code, at, format!("method `{shown}` is not supported on `{owner}`{list}"), near.map(|s| use_instead(at, s)));
    }

    /// rustc wants the receiver's type settled before a method call.
    #[cold]
    fn ambiguous_receiver(&mut self, node: u32, at: (u32, u32)) {
        let n = self.node(node);
        let float = self.is_float(self.res(self.c.tys[node as usize]));
        // `2.sqrt()` wants to be `2.0f64.sqrt()`.
        let whole = !float && !self.p.src(at.0, at.1).starts_with(b"wrapping");
        let ty = if whole { ".0f64" } else if float { "f64" } else { "i32" };
        let mut fix = None;
        let hint = |at, text: &str| Some(insert(at, text, "say which number type"));
        if matches!(n.kind, K::Lit | K::Float) && n.flags & PAREN == 0 {
            if self.p.src(n.start, n.end).last().is_some_and(u8::is_ascii_digit) { fix = hint(n.end, ty) }
        } else if n.kind == K::Path && n.c != NONE && !whole {
            let d = self.c.decls[n.c as usize];
            let declares = |l: &&Node| l.kind == K::Let && l.op == NO_TY && self.p.extra[l.a as usize] == d.start;
            if self.p.nodes.iter().any(|l| declares(&l)) { fix = hint(d.end, &format!(": {ty}")) }
        }
        let msg = format!("the number type must be known before calling `{}`", self.text(at));
        self.report(if float { "ambiguous-float" } else { "ambiguous-integer" }, at, msg, fix);
    }

    fn user_method(&mut self, id: u32, n: Node, t: Tv, (sym, f): (SymId, &'s FnSig)) -> Tv {
        let op = match f.params[0] { crate::Type::Ref(_) => BY_REF, crate::Type::RefMut(_) => BY_MUT, _ => BY_VALUE };
        if op != BY_VALUE {
            if f.from & 1 != 0 { self.fix_address(n.a) } else { self.needs_address(n.a) }
            self.c.needs_flow = true;
        } else {
            self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t);
        }
        self.p.nodes[id as usize].op = op;
        self.p.extra[n.b as usize - 1] = sym.0;
        self.callee(sym);
        self.arguments(n, f, 1, self.name_before(n.b))
    }

    fn callee(&mut self, sym: SymId) { if !self.c.callees.contains(&sym) { self.c.callees.push(sym) } }

    /// `Vec::new()`, `String::from(..)`, `std::process::exit(..)` and, for the
    /// library, operations on memory. None if it is none of these.
    fn special_call(&mut self, id: u32, n: Node, [qs, qe, s, e, _]: [u32; NAME]) -> Option<Tv> {
        let (q, name) = (self.p.src(qs, qe), self.p.src(s, e));
        let first = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        if qe == 0 {
            if !self.tt.sigs.is_library() { return None }
            let op = library::RAW.iter().position(|r| r.name.as_bytes() == name)?;
            for i in 0..n.c {
                let a = self.p.extra[(n.b + i) as usize];
                let want = library::RAW[op].args[i as usize];
                let t = self.expr(a, Exp::Has(want));
                self.coerce(a, t, want);
            }
            let node = &mut self.p.nodes[id as usize];
            (node.kind, node.op) = (K::Raw, op as u8);
            return Some(library::RAW[op].ret);
        }
        let (op, args) = match (q, name) {
            (b"Vec" | b"String", b"new") => (make::NEW, 0),
            (b"Vec" | b"String", b"with_capacity") => (make::CAPACITY, 1),
            (b"Vec", b"from") => (make::ARRAY, 1),
            (b"String", b"from") => (make::TEXT, 1),
            (b"char", _) if let Some(t) = self.char_function(id, n, name, (s, e)) => return Some(t),
            (b"std::process", b"exit") => (0, 1),
            (b"process", b"exit") => {
                self.report("unsupported", (qs, qe), "`use` is not supported, so write the whole path".into(), Some(insert(qs, "std::", "write the whole path")));
                return Some(NEVER);
            }
            (b"Vec" | b"String", _) => {
                let near = suggest(name, [&b"new"[..], b"with_capacity", b"from"].into_iter());
                let m = format!("`{}` is not supported; there are `new`, `with_capacity` and `from`", self.text((qs, e)));
                self.report("unsupported", (s, e), m, near.map(|n| use_instead((s, e), n)));
                for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
                return Some(ERR);
            }
            _ => return None,
        };
        if self.is_const {
            self.report("unsupported", (n.start, n.end), "calling functions in constants is not supported".into(), None);
            return Some(ERR);
        }
        if n.c != args {
            self.wrong_count((s, e), args as usize, n.c);
            for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
            return Some(ERR);
        }
        self.heavy = true;
        let kind = if q == b"std::process" { K::Exit } else { K::Make };
        let result = if kind == K::Exit {
            let t = self.expr(first, Exp::Has(I32));
            self.coerce(first, t, I32);
            NEVER
        } else if op == make::TEXT {
            self.c.needs_flow = true;
            let t = self.any(first, Exp::None);
            let t = self.res(t);
            if t != ERR && t != CHAR && (!self.is_text(t) || t == STRING || t == STR) {
                let m = format!("expected a `&str` or `char` to make a `String` from, found `{}`", self.show(t));
                self.report("type-mismatch", self.span(first), m, (t == STR).then(|| insert(self.node(first).start, "&", "borrow it")));
            }
            STRING
        } else if op == make::ARRAY {
            let t = self.expr(first, Exp::None);
            match self.tt.get(self.res(t)) {
                Some(Def { kind: Kind::Array, elem, .. }) => { self.needs_address(first); self.tt.def(Kind::Vec, elem, 0) }
                _ => {
                    if self.res(t) != ERR { self.report("unsupported", self.span(first), "`Vec::from` is only supported on an array; use `.to_vec()` for a slice".into(), None) }
                    ERR
                }
            }
        } else {
            if args == 1 {
                let t = self.expr(first, Exp::Has(USIZE));
                self.coerce(first, t, USIZE);
            }
            if q == b"String" { STRING } else {
                self.arrays.push(id);
                let elem = self.new_var(ANY);
                self.tt.def(Kind::Vec, elem, 0)
            }
        };
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op, node.a) = (kind, op, first);
        Some(result)
    }

    fn call(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let name = self.name_before(n.b);
        if let Some(t) = self.variant_call(id, n, name, exp) { return t }
        if (name[1] != 0 || self.sigs.is_library()) && let Some(t) = self.special_call(id, n, name) { return t }
        let Some((sym, f)) = self.called(name, (n.start, n.end)) else {
            for i in 0..n.c {
                self.any(self.p.extra[(n.b + i) as usize], Exp::None);
            }
            return ERR;
        };
        if !self.c.callees.contains(&sym) {
            self.c.callees.push(sym);
            if f.ret != crate::Type::Prim(crate::Prim::Unit) && self.sigs.starts(sym) {
                let m = format!("`{}` cannot be called, because it tells about an error itself; put what it does in another function", self.text((name[2], name[3])));
                self.report("unsupported", (name[2], name[3]), m, None);
            } else if !self.is_test && self.sigs.is_test(sym) {
                let at = (name[2], name[3]);
                let m = format!("`{}` is a test, which only other tests can call", self.text(at));
                self.report("call-to-test", at, m, None);
            }
        }
        self.p.nodes[id as usize].a = sym.0;
        self.arguments(n, f, 0, name)
    }

    /// The function a call names; None after reporting that there is none.
    fn called(&mut self, [qs, qe, s, e, hash]: [u32; NAME], whole: (u32, u32)) -> Option<(SymId, &'s FnSig)> {
        let (at, name) = ((s, e), self.p.src(s, e));
        if qe != 0 {
            let q = self.p.src(qs, qe);
            if prim(q).is_some() || q.contains(&b':') {
                self.report("unsupported", (qs, e), format!("`{}` is not supported; call methods as `value.method()`", self.text((qs, e))), None);
                return None;
            }
            let t = self.qualifier((qs, qe))?;
            return match self.member(t, name) {
                Some((sym, Sig::Fn(f))) => Some((sym, f)),
                Some(_) => { self.report("not-a-function", (qs, e), format!("`{}` is a constant, not a function", self.text((qs, e))), None); None }
                None if self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) && name.first().is_some_and(u8::is_ascii_uppercase) => { self.no_variant(t, at, (qs, e)); None }
                None => { self.no_member(t, at, false); None }
            };
        }
        if self.find(s, e, hash).is_some() {
            self.report("not-a-function", at, format!("`{}` is a variable, not a function", self.text(at)), None);
            return None;
        }
        match self.sigs.lookup_hashed(name, hash) {
            Some((_, Sig::Fn(_))) if self.is_const => {
                self.report("unsupported", whole, "calling functions in constants is not supported".into(), None);
                None
            }
            Some((sym, Sig::Fn(f))) => Some((sym, f)),
            Some(_) => { self.report("not-a-function", at, format!("`{}` is not a function", self.text(at)), None); None }
            None => {
                if let Some(p) = self.inside(name, true) {
                    let m = format!("there is no function `{0}` outside `impl`; write `{p}{0}(..)`", self.text(at));
                    self.report("unknown-function", at, m, Some(insert(at.0, p, "say where it is")));
                    return None;
                }
                let near = suggest(name, self.sigs.names(|s| matches!(s, Sig::Fn(_))));
                if name == b"drop" {
                    self.report("unsupported", at, "`drop` is not supported; put what needs the value in a block of its own, which frees it at the end".into(), None);
                    return None;
                }
                let near = near.or_else(|| [&b"println"[..], b"print", b"eprintln", b"eprint", b"format", b"panic", b"assert", b"assert_eq", b"assert_ne"]
                    .contains(&name).then(|| format!("{}!", self.text(at))));
                self.report("unknown-function", at, format!("there is no function `{}`", self.text(at)), near.map(|s| use_instead(at, s)));
                None
            }
        }
    }

    /// Check the arguments of a call and return its result type. `skip`: the
    /// receiver of a method is already checked.
    fn arguments(&mut self, n: Node, f: &'s FnSig, skip: usize, name: [u32; NAME]) -> Tv {
        let params = &f.params[skip.min(f.params.len())..];
        let right_count = params.len() == n.c as usize;
        if !right_count {
            let at = (name[2], name[3]);
            let s = if params.len() == 1 { "" } else { "s" };
            let msg = format!("`{}` takes {} argument{s}, but {} were given", self.text(at), params.len(), n.c);
            self.report("wrong-argument-count", (n.start, n.end), msg, None);
        }
        for i in 0..n.c as usize {
            let a = self.p.extra[n.b as usize + i];
            let want = if right_count { self.declared(&params[i], At::Sig) } else { ERR };
            if want >= DEF || self.p.nodes[a as usize].kind == K::Ref || want == ERR {
                self.argument(a, want);
                if want == ERR { continue }
                if params[i] == crate::Type::StaticStr { self.keep(a, want) }
                // The result may lead to the variable.
                let m = self.node(a);
                if f.from >> (i + skip) & 1 != 0 && m.kind == K::Ref && !self.tt.is_unsized(self.behind(want)) { self.fix_address(m.a) }
            } else {
                let t = self.expr(a, Exp::Has(want));
                self.coerce(a, t, want);
            }
        }
        if f.from != 0 { (self.c.keeps, self.c.needs_flow) = (true, true) }
        self.declared(&f.ret, At::Sig)
    }

    /// A type in the signature of another function.
    #[inline]
    fn declared(&mut self, t: &'s crate::Type, at: At) -> Tv {
        if let crate::Type::Prim(p) = t { return *p as Tv }
        self.tt.resolve(t, "", at).unwrap_or_else(|e| {
            self.tt.blocked = true;
            if let Trouble::Cycle(at) = e { self.tt.cycle = Some(at) }
            ERR
        })
    }

    /// An argument that is, or may have to be, a reference.
    fn argument(&mut self, a: u32, want: Tv) {
        self.brief = a;
        if !self.is_reference(want) {
            // If the signature is wrong, that says nothing about the argument.
            if want == ERR { self.any(a, Exp::None); return }
            let t = self.expr(a, Exp::Has(want));
            self.coerce(a, t, want);
            return;
        }
        self.c.needs_flow = true;
        let t = self.any(a, Exp::Has(want));
        let t = self.res(t);
        if t == ERR || t == NEVER || !self.refer(a, t, want, true) { return }
        if let Node { kind: K::Ref, a, .. } = self.node(a) { self.needs_address(a) }
    }

    /// Require that `a`, of type `t`, is or turns into a reference of type `want`, and note how
    /// it is passed on. `call`: to a call that only looks at it.
    fn refer(&mut self, a: u32, t: Tv, want: Tv, call: bool) -> bool {
        let Some((target, to)) = self.pointee(want) else { return false };
        let a = self.tail(a);
        let n = self.node(a);
        // What is not known yet becomes this very type.
        let t = if self.is_unknown(t) && self.unify(t, want) { self.res(t) } else { t };
        let expected = |c: &Self| format!("expected `{}`, found `{}`", c.show(want), c.show(t));
        if self.is_unknown(t) { self.unknown_type(a); return false }
        let Some((kind, have)) = self.pointee(t) else {
            let msg = expected(self);
            let sign = if target == Kind::RefMut { "&mut " } else { "&" };
            let fits = t != UNIT && self.fits(t, to);
            let fix = if fits && (self.is_operand(n) || n.kind == K::Deref) {
                Some(insert(n.start, sign, "borrow it"))
            } else {
                (t == CHAR && to == STR && n.kind == K::Char).then(|| {
                    let s = self.text((n.start + 1, n.end - 1));
                    let s = if s == "\"" { "\\\"".into() } else { s };
                    Fix { description: "write text".into(), start: n.start, end: n.end, replacement: format!("\"{s}\"") }
                })
            };
            self.report("type-mismatch", (n.start, n.end), msg, fix);
            return false;
        };
        if target == Kind::RefMut && kind == Kind::Ref {
            let fix = (n.kind == K::Ref).then(|| insert(n.start + 1, "mut ", "borrow it mutably"));
            let msg = expected(self);
            self.report("type-mismatch", (n.start, n.end), msg, fix);
            return false;
        }
        self.c.passes_mut |= target == Kind::RefMut && n.kind != K::Ref;
        if n.kind == K::Path && t != REF_STR && (call || kind == Kind::RefMut) {
            self.p.nodes[a as usize].op = PASS_ON | if target == Kind::RefMut { PASS_MUT } else { 0 };
        }
        if self.fits(have, to) {
            let slice = self.tt.kind(to) == Some(Kind::Slice) && self.tt.kind(have) != Some(Kind::Slice);
            if slice && matches!(n.kind, K::Path | K::Ref) { self.p.nodes[a as usize].op |= PASS_SLICE }
            return true;
        }
        let at = if n.kind == K::Ref { self.span(n.a) } else { (n.start, n.end) };
        let msg = expected(self);
        // `&s` for a `&[u8]`
        let bytes = self.is_text(have) && self.tt.get(to).is_some_and(|d| d.kind == Kind::Slice && self.res(d.elem) == U8);
        let fix = (bytes && n.kind == K::Ref && self.is_operand(self.node(n.a))).then(|| {
            Fix { description: "take its bytes".into(), start: n.start, end: n.end, replacement: format!("{}.as_bytes()", self.text(at)) }
        });
        self.report("type-mismatch", at, msg, fix);
        false
    }

    /// Does a reference to a `t` turn into one to a `to`?
    fn fits(&mut self, t: Tv, to: Tv) -> bool {
        if to == STR { return matches!(t, STR | STRING | REF_STR) }
        if let (Some(want), Some(have)) = (self.tt.get(to), self.tt.get(t)) && want.kind == Kind::Slice && matches!(have.kind, Kind::Array | Kind::Vec) {
            return self.unify(have.elem, want.elem);
        }
        self.unify(t, to)
    }

    // -------------------------------------------- Assignment

    fn assign(&mut self, n: Node) -> Tv {
        let ty = self.any(n.a, Exp::None);
        let mut ty = self.res(ty);
        let target = self.node(n.a);
        if matches!(target.kind, K::Const | K::Str) {
            self.report("invalid-assignment", (target.start, target.end), "a constant cannot be assigned to".into(), None);
            ty = ERR;
        } else if self.tt.is_unsized(ty) {
            ty = self.unsized_value(n.a, ty, Exp::None);
        }
        if n.kind == K::Assign {
            let t = self.expr(n.b, if ty == ERR { Exp::None } else { Exp::Has(ty) });
            if self.tt.is_ref(ty) && self.forgot_star(target, ty, t) {
                self.c.tys[n.a as usize] = ERR;
                return UNIT;
            }
            self.coerce(n.b, t, ty);
            self.heavy |= ty >= STRUCT && !self.tt.is_copy(&self.c.vars, ty);
        } else {
            let t = self.any(n.b, Exp::None);
            let b = self.node(n.b);
            // Rust then evaluates the left side first, as nobody expects.
            if b.kind == K::Ref && t != ERR && ty < STRUCT {
                let fix = Fix { description: "leave out `&`".into(), start: b.start, end: self.node(b.a).start, replacement: String::new() };
                self.report("unsupported", (b.start, b.end), "leave out the `&` before a number".into(), Some(fix));
                return UNIT;
            }
            self.operator(n.a, n.op, "=", (n.start, n.end), (n.a, ty), (n.b, t));
            // That was refused, and nothing else is to be said of it.
            if self.is_reference(ty) {
                self.c.tys[n.a as usize] = ERR;
                return UNIT;
            }
        }
        match self.base(n.a) {
            Some(d) => {
                // A variable that is `mut` and has a value can always be assigned.
                let d = &self.c.decls[d as usize];
                self.c.needs_flow |= !d.mutable || d.ty >= DEF;
            }
            None if self.is_behind(n.a) => self.c.needs_flow = true,
            None if ty != ERR => {
                self.report("unsupported", (target.start, target.end), "assigning to a part of a temporary value is not supported".into(), None);
            }
            None => {}
        }
        UNIT
    }

    /// `r = 5` where `*r = 5` was meant: report it.
    fn forgot_star(&mut self, target: Node, ty: Tv, value: Tv) -> bool {
        let (elem, value) = (self.behind(ty), self.res(value));
        if value == ERR || value == NEVER || self.is_reference(value) || self.is_unknown(value) || !self.unify(value, elem) { return false }
        let name = self.text((target.start, target.end));
        let (change, fix) = if self.tt.kind(ty) == Some(Kind::RefMut) {
            (format!("to change what it refers to, write `*{name} = ...`"), Some(insert(target.start, "*", "assign to what it refers to")))
        } else {
            ("what it refers to cannot be changed; it must be `&mut`".into(), None)
        };
        self.report("type-mismatch", (target.start, target.end), format!("`{name}` is a reference, `{}`; {change}", self.show(ty)), fix);
        true
    }

    /// The variable at the start of a place, reference or not.
    fn base(&self, mut id: u32) -> Option<u32> {
        loop {
            let n = &self.p.nodes[id as usize];
            match n.kind {
                K::Field | K::Index | K::Part | K::Deref => id = n.a,
                K::Path if n.c != NONE => return Some(n.c),
                _ => return None,
            }
        }
    }

    /// Is this place reached through a reference?
    fn is_behind(&self, mut id: u32) -> bool {
        loop {
            let n = &self.p.nodes[id as usize];
            if !matches!(n.kind, K::Field | K::Index | K::Deref) { return false }
            id = n.a;
            if self.tt.is_ref(self.res(self.c.tys[id as usize])) { return true }
        }
    }

    // -------------------------------------------- Control flow

    fn if_expr(&mut self, id: u32, exp: Exp) -> Tv {
        // An open type says nothing to the branches, and a cast does not reach them.
        let want = match exp { Exp::Has(t) if !self.is_unknown(self.res(t)) => Some(t), _ => None };
        let branch_exp = match exp { Exp::Elem(_) => exp, _ => want.map_or(Exp::None, Exp::Has) };
        let mut ty = NEVER;
        // Whether every branch so far diverges, and whether that settles the whole.
        let (mut all, mut diverges) = (true, false);
        let mut cur = id;
        loop {
            let n = self.node(cur);
            let base = self.scope.len();
            self.diverges = false;
            self.condition(n.a);
            diverges |= all && self.diverges;
            self.diverges = false;
            let t = self.expr(n.b, branch_exp);
            all &= self.diverges;
            // What the condition binds is only there in the block.
            self.scope.truncate(base);
            if n.c == NONE {
                all = false;
                let t = self.res(t);
                let good = t == UNIT || t == ERR || t == NEVER || self.unify(t, UNIT);
                let want = want.map_or(UNIT, |w| self.res(w));
                if !good || want != UNIT && want != ERR || ty != NEVER && !self.unify(ty, UNIT) {
                    self.missing_else(id, n, if good { if want != UNIT { want } else { ty } } else { t });
                    ty = ERR;
                } else {
                    ty = UNIT;
                }
                break;
            }
            ty = self.branch(n.b, t, ty, want);
            let e = self.node(n.c);
            if e.kind == K::If && e.flags & PAREN == 0 { cur = n.c; continue }
            self.diverges = false;
            let t = self.expr(n.c, branch_exp);
            all &= self.diverges;
            ty = self.branch(n.c, t, ty, want);
            break;
        }
        self.diverges = diverges || all;
        if ty == NEVER { self.assumed(exp) } else { ty }
    }

    /// The condition of `if` or `while`.
    fn condition(&mut self, node: u32) {
        let n = self.node(node);
        if n.kind != K::Assign {
            let t = self.expr(node, Exp::Has(BOOL));
            self.coerce(node, t, BOOL);
            return;
        }
        // Surely meant as a comparison, so check it as one.
        let target = self.node(n.a);
        let l = self.expr(n.a, Exp::None);
        let r = self.expr(n.b, Exp::None);
        self.operator(node, CMP, "", (n.start, n.end), (n.a, l), (n.b, r));
        let rest = &self.p.lx.src[target.end as usize..];
        let at = target.end + rest.iter().position(|&c| c == b'=').unwrap_or(0) as u32;
        let fix = Fix { description: "compare with `==`".into(), start: at, end: at + 1, replacement: "==".into() };
        self.report("assignment-in-condition", (n.start, n.end), "this assigns; to compare, use `==`".into(), Some(fix));
    }

    #[cold]
    fn missing_else(&mut self, whole: u32, n: Node, t: Tv) {
        let msg = format!("this `if` needs an `else`, because its value is used as `{}`", self.show(t));
        let start = self.p.nodes[whole as usize].start;
        self.report("missing-else", (start, n.end), msg, None);
    }

    /// Combine the type of one more branch with that of the earlier ones.
    fn branch(&mut self, node: u32, t: Tv, so_far: Tv, want: Option<Tv>) -> Tv {
        if let Some(w) = want {
            self.coerce(node, t, w);
            return if t == NEVER { so_far } else { w };
        }
        if so_far == NEVER || t == NEVER { return if t == NEVER { so_far } else { t } }
        // Nothing says which type is wanted, so a `&mut` is not lent but moved.
        let (f, w) = (self.res(t), self.res(so_far));
        if self.tt.kind(w) == Some(Kind::RefMut) && self.tt.kind(f) == Some(Kind::RefMut) {
            if !self.unify(f, w) { self.mismatch(node, f, w, false) }
        } else { self.coerce(node, t, so_far); }
        if self.res(so_far) == ERR { t } else { so_far }
    }

    fn push_loop(&mut self, kind: LoopKind, want: Option<Tv>) {
        self.loops.push(Loop { kind, want, ty: NEVER, any_break: false, may_break: false });
    }

    fn while_loop(&mut self, n: Node) -> Tv {
        self.push_loop(LoopKind::WhileCond, None);
        let base = self.scope.len();
        self.condition(n.a);
        if let Some(l) = self.loops.last_mut() { l.kind = LoopKind::While }
        let t = self.expr(n.b, Exp::Has(UNIT));
        self.coerce(n.b, t, UNIT);
        self.loops.pop();
        self.scope.truncate(base);
        // Even if the condition or body always returns.
        self.diverges = false;
        UNIT
    }

    fn for_loop(&mut self, n: Node) -> Tv {
        let at = n.a as usize;
        let [s, e, hash, to, fs, fe, fhash, more] = std::array::from_fn(|k| self.p.extra[at + k]);
        let pair = fs != NONE;
        let (mut first, mut ty) = (ERR, ERR);
        if n.op != range::OTHER {
            ty = self.range(n.b, to);
            if pair && ty != ERR { self.no_pair(n.b) }
        } else if let Some((head, item)) = self.head(n.b) {
            ty = item;
            if head.enumerate || head.over == Over::CharIndices { first = USIZE }
            if pair != (first != ERR) && item != ERR { if pair { self.no_pair(n.b) } else { self.wants_pair((s, e)) } }
            if head.over == Over::Elements(By::Value) && self.tt.kind(self.res(self.c.tys[head.of as usize])) == Some(Kind::Array) {
                self.elements(head.of);
            }
            self.p.extra[at + 3] = self.c.heads.len() as u32;
            self.c.heads.push(head);
        }
        if more & BY_COPY != 0 && ty != ERR {
            let elem = self.behind(ty);
            if !self.tt.is_ref(ty) || elem == STR || !self.tt.is_copy(&self.c.vars, elem) {
                let m = format!("`&` in a pattern copies what a reference leads to, but here is a `{}`; leave it out", self.show(ty));
                self.report("type-mismatch", (s, e), m, None);
            }
            ty = elem;
        }
        let diverges = self.diverges;
        let base = self.scope.len();
        if pair && more & FIRST_WILD == 0 {
            self.p.extra[at + 6] = self.declare((fs, fe), fhash, first, more & FIRST_MUT != 0, true);
        }
        if n.flags & WILD == 0 {
            if pair && more & FIRST_WILD == 0 && self.p.src(fs, fe) == self.p.src(s, e) {
                self.report("duplicate-name", (s, e), format!("`{}` is declared twice", self.text((s, e))), None);
            }
            self.p.extra[at + 2] = self.declare((s, e), hash, ty, n.flags & MUT != 0, true);
        }
        self.push_loop(LoopKind::While, None);
        let t = self.expr(n.c, Exp::Has(UNIT));
        self.coerce(n.c, t, UNIT);
        self.loops.pop();
        self.scope.truncate(base);
        self.diverges = diverges;
        UNIT
    }

    #[cold]
    fn no_pair(&mut self, head: u32) {
        let at = self.span(head);
        let fix = matches!(self.node(head).kind, K::Method).then(|| insert(at.1, ".enumerate()", "count along"));
        self.report("type-mismatch", at, "this gives one value at a time, not a pair; `.enumerate()` adds a number".into(), fix);
    }
    #[cold]
    fn wants_pair(&mut self, at: (u32, u32)) {
        let name = self.text(at);
        let fix = Fix { description: "take the pair apart".into(), start: at.0, end: at.1, replacement: format!("(i, {name})") };
        self.report("type-mismatch", at, "this gives a number and a value; write `(i, x)` for them".into(), Some(fix));
    }

    /// What follows the `in`, if it is not a plain range, and the type of the items.
    /// None after reporting a fault.
    fn head(&mut self, id: u32) -> Option<(Head, Tv)> {
        let mut h = Head { over: Over::Range, of: id, reverse: false, enumerate: false, step: NONE, taken: false };
        let mut n = self.node(id);
        // What is done to the items, the last first.
        let mut steps = vec![];
        loop {
            if n.kind != K::Method { break }
            let [_, _, s, e, _] = self.name_before(n.b);
            let name = self.p.src(s, e);
            let args = match name { b"enumerate" | b"rev" => 0, b"step_by" => 1, _ => break };
            if n.c != args { self.wrong_count((s, e), args as usize, n.c); return None }
            steps.push((name, (s, e), if args == 1 { self.p.extra[n.b as usize] } else { NONE }));
            h.of = n.a;
            n = self.node(n.a);
        }
        let item = self.head_items(&mut h, n)?;
        let is_range = h.over == Over::Range;
        if let (Some(&(name, at, _)), Over::Elements(_)) = (steps.last(), h.over) && n.kind != K::Method {
            let m = format!("only what `.iter()` and the like give has `.{}()`", String::from_utf8_lossy(name));
            self.report("unknown-method", at, m, Some(insert(at.0, "iter().", "borrow the elements")));
            return None;
        }
        // Ranges and elements can be gone through backwards, and only ranges in steps.
        for (i, &(name, at, arg)) in steps.iter().rev().enumerate() {
            let fine = match name {
                b"rev" => { h.reverse = true; i == 0 && (is_range || matches!(h.over, Over::Elements(_))) }
                b"step_by" => {
                    let t = self.expr(arg, Exp::Has(USIZE));
                    self.coerce(arg, t, USIZE);
                    let first = h.step == NONE;
                    h.step = arg;
                    is_range && first && !h.enumerate
                }
                _ => !std::mem::replace(&mut h.enumerate, true) && h.over != Over::CharIndices,
            };
            if !fine {
                let m = format!("`.{}()` is not supported here; ranges have `rev`, `step_by` and `enumerate` in this order, and `iter` has `rev` and `enumerate`", self.text(at));
                self.report("unsupported", at, m, None);
                return None;
            }
        }
        if item != ERR && h.over == Over::Elements(By::Value) && steps.iter().any(|s| s.0 == b"rev") {
            self.report("unsupported", self.span(id), "going backwards through a vector while taking it apart is not supported; use `.iter().rev()`".into(), None);
            return None;
        }
        Some((h, item))
    }

    /// The type of the items of `h.of`, whose node is `n`. Sets `h.over`.
    fn head_items(&mut self, h: &mut Head, n: Node) -> Option<Tv> {
        self.c.needs_flow = true;
        if n.kind == K::Range {
            if n.a == NONE || n.b == NONE {
                self.report("unsupported", (n.start, n.end), "a range without a start or an end is not supported here; use `loop`".into(), None);
                return None;
            }
            let t = self.range(n.a, n.b);
            if t == CHAR {
                self.report("unsupported", (n.start, n.end), "a range of characters is only supported on its own, without `.rev()` and the like".into(), None);
                return None;
            }
            return (t != ERR).then_some(t);
        }
        if n.kind == K::Method {
            let [_, _, s, e, _] = self.name_before(n.b);
            let name = self.p.src(s, e);
            let over = match name {
                b"iter" => Over::Elements(By::Ref), b"iter_mut" => Over::Elements(By::RefMut), b"into_iter" => Over::Elements(By::Value),
                b"chars" => Over::Chars, b"char_indices" => Over::CharIndices, b"bytes" => Over::Bytes,
                b"split" => Over::Split(NONE), b"split_whitespace" => Over::Words, b"lines" => Over::Lines,
                _ => Over::Range,
            };
            if over != Over::Range {
                let t = self.any(n.a, Exp::None);
                let whole = self.res(t);
                let t = self.behind(whole);
                if t == ERR { return None }
                if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return None }
                let split = over == Over::Split(NONE);
                if n.c != split as u32 { self.wrong_count((s, e), split as usize, n.c); return None }
                (h.over, h.of) = (over, n.a);
                if split { let a = self.p.extra[n.b as usize]; h.over = Over::Split(a); self.pattern(a) }
                if let Over::Elements(by) = over {
                    if let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array)) {
                        if by == By::Value && self.tt.is_ref(whole) {
                            self.report("unsupported", (s, e), "`into_iter()` on a reference is not supported; use `iter()`".into(), None);
                            return None;
                        }
                        self.needs_address(n.a);
                        return Some(self.item(d.elem, by));
                    }
                } else if self.is_text(t) {
                    return Some(match over { Over::Chars | Over::CharIndices => CHAR, Over::Bytes => U8, _ => REF_STR });
                }
                self.no_method(t, name, (s, e));
                return None;
            }
        }
        if n.kind == K::Ref {
            let t = self.any(h.of, Exp::None);
            let t = self.res(t);
            let d = self.tt.get(t)?;
            let list = self.tt.get(self.res(d.elem)).filter(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array));
            let Some(list) = list else { return self.no_loop(h.of, t) };
            self.needs_address(n.a);
            let by = if d.kind == Kind::RefMut { By::RefMut } else { By::Ref };
            (h.over, h.of) = (Over::Elements(by), n.a);
            return Some(self.item(list.elem, by));
        }
        let t = self.any(h.of, Exp::None);
        let t = self.res(t);
        if t == ERR { return None }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(h.of); return None }
        let by = match self.tt.kind(t) { Some(Kind::Ref) => By::Ref, Some(Kind::RefMut) => By::RefMut, _ => By::Value };
        let list = self.tt.get(self.behind(t)).filter(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array));
        let Some(list) = list else { return self.no_loop(h.of, t) };
        if by == By::RefMut { (h.taken, self.c.keeps, self.c.needs_flow) = (true, true, true) }
        if list.kind == Kind::Slice && by == By::Value { self.unsized_value(h.of, t, Exp::None); return None }
        self.needs_address(h.of);
        h.over = Over::Elements(by);
        Some(self.item(list.elem, by))
    }
    /// The type of the items when going over elements of type `elem`.
    fn item(&mut self, elem: Tv, by: By) -> Tv {
        let elem = self.res(elem);
        match by { By::Value => elem, By::Ref => self.tt.def(Kind::Ref, elem, 0), By::RefMut => self.tt.def(Kind::RefMut, elem, 0) }
    }

    #[cold]
    fn no_loop(&mut self, id: u32, t: Tv) -> Option<Tv> {
        let (at, name) = (self.span(id), self.text(self.span(id)));
        let mut fix = None;
        let mut m = format!("`{}` cannot be looped over", self.show(t));
        if self.is_text(t) {
            m.push_str("; use `.chars()`, `.bytes()`, `.lines()` or `.split_whitespace()`");
            fix = Some(insert(at.1, ".chars()", "go over the characters"));
        } else if self.is_int(t) {
            m.push_str("; write a range");
            fix = Some(insert(at.0, "0..", "count from 0"));
        }
        if name.starts_with('&') { fix = None }
        self.report("bad-loop", at, m, fix);
        None
    }

    /// The type of the numbers or characters in `a..b`.
    fn range(&mut self, a: u32, b: u32) -> Tv {
        let ty = self.expr(a, Exp::None);
        let t = self.expr(b, Exp::Has(ty));
        let ty = self.res(ty);
        if ty == ERR { return ERR }
        if ty == NEVER || self.is_unknown(ty) { self.unknown_type(a); return ERR }
        self.coerce(b, t, ty);
        let ty = self.res(ty);
        if self.is_int(ty) || ty == CHAR { return ty }
        let at = (self.node(a).start, self.node(b).end);
        let m = format!("a range of `{}` cannot be looped over, only one of integers or characters", self.show(ty));
        self.report("bad-loop", at, m, None);
        ERR
    }

    /// An array that is looped over by value.
    fn elements(&mut self, id: u32) {
        let t = self.behind(self.res(self.c.tys[id as usize]));
        let elem = self.tt.get(t).map_or(ERR, |d| self.res(d.elem));
        if self.is_open(elem) { return self.waits.push((Wait::Elements(id), self.span(id), elem)) }
        self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, elem);
    }

    fn loop_expr(&mut self, n: Node, exp: Exp) -> Tv {
        let want = match exp { Exp::Has(t) => Some(t), _ => None };
        self.push_loop(LoopKind::Loop, want);
        let t = self.expr(n.a, Exp::Has(UNIT));
        self.coerce(n.a, t, UNIT);
        let Some(l) = self.loops.pop() else { return ERR };
        self.diverges = !l.may_break;
        match l.ty { NEVER if l.any_break => self.assumed(exp), t => t }
    }

    /// The type rustc gives an expression in which every branch diverges: the
    /// one the context wants, or an open one. It matters only to `!` and `-`.
    fn assumed(&mut self, exp: Exp) -> Tv {
        match exp { Exp::Has(t) if !self.is_unknown(self.res(t)) => t, _ => self.new_var(ANY_NEVER) }
    }

    #[cold]
    fn jump_in_condition(&mut self, n: Node) {
        let msg = "`break` and `continue` cannot be used in the condition of a `while`".into();
        self.report("jump-in-condition", (n.start, n.end), msg, None);
    }

    fn break_expr(&mut self, id: u32, n: Node) -> Tv {
        let Some(l) = self.loops.last().copied() else {
            if n.a != NONE { self.expr(n.a, Exp::None); }
            self.report("outside-loop", (n.start, n.end), "`break` outside of a loop".into(), None);
            return NEVER;
        };
        if l.kind != LoopKind::Loop {
            if n.a != NONE { self.expr(n.a, Exp::None); }
            if l.kind == LoopKind::WhileCond {
                self.jump_in_condition(n);
            } else if n.a != NONE {
                self.report("break-with-value", (n.start, n.end), "only `loop` can be given a value by `break`".into(), None);
            }
        }
        let mut ty = l.ty;
        if l.kind == LoopKind::Loop {
            // The first break decides the type when nothing around the loop does.
            let want = l.want.or(if ty == NEVER { None } else { Some(ty) });
            let (node, t) = if n.a == NONE { (id, UNIT) } else { (n.a, self.expr(n.a, want.map_or(Exp::None, Exp::Has))) };
            // The value may itself contain a break: `break break 1`.
            ty = self.loops.last().map_or(ty, |l| l.ty);
            ty = self.branch(node, t, ty, l.want);
        }
        let reached = !self.diverges;
        if let Some(l) = self.loops.last_mut() {
            l.ty = ty;
            l.any_break = true;
            l.may_break |= reached;
        }
        NEVER
    }

    fn return_expr(&mut self, n: Node) -> Tv {
        let ret = self.ret;
        if self.is_const {
            self.report("unsupported", (n.start, n.end), "`return` is not supported in constants".into(), None);
        } else if n.a != NONE {
            let t = self.expr(n.a, Exp::Has(ret));
            self.coerce(n.a, t, ret);
        } else if ret != UNIT && ret != ERR {
            let msg = format!("`return` needs a value of type `{}` here", self.show(ret));
            self.report("missing-return-value", (n.start, n.end), msg, None);
        }
        NEVER
    }

    // -------------------------------------------- Macros

    fn print(&mut self, n: Node) -> Tv {
        let args = n.a..n.a + n.b;
        // These macros take references, so an argument must not be changed by a later one.
        self.c.needs_flow |= n.b > 1 && n.flags & ASG != 0;
        for i in args.clone() {
            let a = self.p.extra[i as usize];
            self.operand(a);
        }
        self.heavy |= n.op != print::STDOUT;
        for i in args.end..args.end + n.c {
            let p = self.p.extra[i as usize];
            if p & PIECE != 0 { continue }
            let a = self.p.extra[(n.a + (p & ((1 << SPEC) - 1))) as usize];
            let spec = self.p.specs[(p >> SPEC) as usize];
            let mut t = self.res(self.c.tys[a as usize]);
            while self.tt.is_ref(t) { t = self.behind(t) }
            if t == ERR || t == NEVER { continue }
            let digits = spec.digits.is_some() && spec == Spec { digits: spec.digits, ..Spec::default() } && self.is_float(t);
            self.heavy |= !(spec.is_plain() && t != UNIT && (t < STRUCT || self.is_text(t)) || digits);
            let count = self.p.diags.len();
            self.printable(self.span(a), t, &spec);
            if self.p.diags.len() > count && spec.is_plain() && self.tt.is_debug(&self.c.vars, t) {
                let fix = self.braces(n, self.span(a)).map(|at| insert(at, ":?", "print it for debugging"));
                self.p.diags[count].fix = fix;
            }
        }
        match n.op { print::STRING => STRING, print::PANIC => NEVER, _ => UNIT }
    }

    /// Where the `}` stands of a value written in the text at `a`, or by the first `{}` if
    /// there is only one.
    #[cold]
    fn braces(&self, n: Node, a: (u32, u32)) -> Option<u32> {
        let text = self.p.src(n.start, n.end);
        let after = |at: u32| self.p.src(at, at + 1) == b"}";
        if self.p.src(a.0 - 1, a.0) == b"{" && after(a.1) { return Some(a.1) }
        let mut found = text.windows(2).enumerate().filter(|(_, w)| *w == b"{}").map(|(i, _)| n.start + i as u32 + 1);
        found.next().filter(|_| found.next().is_none())
    }

    /// Require that a value of type `t`, no reference, can be written in this way.
    fn printable(&mut self, at: (u32, u32), t: Tv, f: &Spec) {
        if self.is_open(t) { return self.waits.push((Wait::Print(*f), at, t)) }
        if f.radix != 0 {
            if self.is_int(t) || self.is_unknown(t) { return }
            let m = format!("`{{:{}}}` is only for integers, and this is `{}`", f.radix as char, self.show(t));
            return self.report("not-printable", at, m, None);
        }
        if !f.debug {
            if t != UNIT && (t < STRUCT || self.is_text(t)) || self.tt.kind(t) == Some(Kind::Fault) { return }
            let m = if t == UNIT { "a `()` value cannot be printed with `{}`".to_string() } else if self.tt.is_debug(&self.c.vars, t) {
                format!("a `{}` cannot be printed with `{{}}`; use `{{:?}}`", self.show(t))
            } else {
                format!("a `{}` cannot be printed; derive `Debug` for it and use `{{:?}}`", self.show(t))
            };
            return self.report("not-printable", at, m, None);
        }
        if !self.tt.is_debug(&self.c.vars, t) {
            let m = format!("a `{}` cannot be printed, because something in it does not derive `Debug`", self.show(t));
            return self.report("not-printable", at, m, None);
        }
        // A variant without values is written as it is.
        let fields = |t| self.tt.as_struct(t).is_some_and(|s| s.variants.is_none() || s.count > 0);
        if self.tt.any(&self.c.vars, t, &fields) && *f != (Spec { debug: true, ..Spec::default() }) {
            self.report("unsupported", at, "for structs and enums, `{:?}` cannot be combined with a width or precision".into(), None);
        }
    }

    fn assert_cmp(&mut self, n: Node, id: u32) -> Tv {
        self.assert_equal(n, id);
        // The message comes after the comparison, which may say what a number is.
        if n.c != NONE { let d = self.diverges; self.any(n.c, Exp::None); self.diverges = d }
        UNIT
    }
    fn assert_equal(&mut self, n: Node, id: u32) {
        let l = self.operand(n.a);
        let r = self.operand(n.b);
        // Both are looked at until the message is done.
        self.c.needs_flow |= [n.b, n.c].iter().any(|&i| i != NONE && self.p.nodes[i as usize].flags & ASG != 0);
        let (lt, rt) = (self.res(l), self.res(r));
        // As for `==`, a right side that never finishes is fine beside a known type.
        let known = lt < PRIMS && lt != UNIT;
        for (node, t) in [(n.a, lt), (n.b, rt)] {
            if t == NEVER || self.is_unknown(t) {
                if node == n.b && known { self.coerce(node, t, lt); } else { self.unknown_type(node); }
                return;
            }
        }
        if lt == ERR || rt == ERR { return }
        let whole = (n.start, n.end);
        if lt == UNIT && rt == UNIT {
            self.report("unsupported", whole, "comparing `()` values is not supported".into(), None);
            return;
        }
        let before = self.p.diags.len();
        if lt >= STRUCT || rt >= STRUCT {
            // This says so where the two are not numbers, and leaves the node to be an assertion.
            if let Ok((a, b)) = self.comparison(id, CMP, whole, (n.a, lt), (n.b, rt)) && !self.unify(b, a) { self.mismatch(n.b, rt, lt, false) }
            self.p.nodes[id as usize].kind = K::AssertCmp;
        } else if !self.unify(rt, lt) {
            self.mismatch(n.b, rt, lt, false);
        }
        if self.p.diags.len() > before { return }
        for (node, t) in [(n.a, lt), (n.b, rt)] {
            let mut t = t;
            while self.tt.is_ref(t) { t = self.behind(t) }
            self.debugged(self.span(node), t);
            if self.p.diags.len() > before { break }
        }
    }
    fn debugged(&mut self, at: (u32, u32), t: Tv) {
        if self.is_open(t) { return self.waits.push((Wait::Debug, at, t)) }
        if self.tt.is_debug(&self.c.vars, t) { return }
        let m = format!("`{}` must derive `Debug` to be compared here, because a failure prints it", self.show(t));
        self.report("not-printable", at, m, None);
    }
}

/// A fix that writes another name.
fn use_instead(at: (u32, u32), name: String) -> Fix {
    Fix { description: format!("use `{name}`"), start: at.0, end: at.1, replacement: name }
}

/// The machine type of what is a number or bool.
pub fn scalar(t: Tv) -> Ty { if t < PRIMS { machine(t) } else { Ty::Unit } }
