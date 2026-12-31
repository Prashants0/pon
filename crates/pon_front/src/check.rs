//! Names and types.
//!
//! One walk in the order of rustc's type checker, because rustc's inference
//! depends on order: a method call needs its receiver's type to be known by
//! then. What depends on the order things run in (initialisation, moves,
//! borrows, mutability) is checked afterwards by `flow`, and only in functions
//! where something here says there may be something to find (`needs_flow`).
use crate::consts::Tree;
use crate::builtin::{self, Arg, BY_MUT, BY_REF, BY_VALUE, CLONE, CONCAT, Gives, Needs, SLICE, TEXT};
use crate::instance::{self, BOXED};
use crate::item::{Header, prim};
use crate::list::{List, reused};
use crate::modules::Space;
use crate::parse::*;
use crate::scan::insert;
use crate::traits::{Trait, Want};
use crate::types::*;
use crate::{FnSig, Known, Prim, Sig, Sigs, consts, diag_fix, library, suggest};
use pon_ir::{BinOp, Fix, SymId, Ty};

/// What of a node has a type that is written, if not the type argument of that number.
pub mod says {
    /// Its value.
    pub const WHOLE: u32 = u32::MAX;
    /// `Self` where the function that is called stands.
    pub const AROUND: u32 = u32::MAX - 1;
    /// What the receiver is or leads to.
    pub const BEHIND: u32 = u32::MAX - 2;
    /// It is not a node, but a pattern.
    pub const PATTERN: u32 = 1 << 31;
}

mod call;
mod choice;
mod closure;
mod cover;
mod holder;
mod iterate;
mod operator;
pub use call::{Called, Kept, Plan, Planned};
pub use choice::Taken;
pub use closure::{Hold, Inner, Keep};
pub(crate) use choice::{children, first_part};
use iterate::KNOWN;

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
    /// Something that this `dyn` can be made of.
    Like(Tv),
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
    Order,
    /// It can be written in this way, or is compared by an assertion.
    Print(Spec),
    Debug,
    /// The error of a `?`, which must be this one of the function.
    Error(u32, Tv),
    /// It is let go of at once, which rustc refuses for a lock.
    Unlock,
    /// What is looked for in a text.
    Pattern,
}

#[derive(Clone, Copy, PartialEq)]
enum LoopKind { Loop, While, WhileCond }
reused!(Decl, Loop);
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

#[derive(Default)]
pub struct Checked {
    pub tys: List<Tv>,
    /// Nodes from here on were added by the checker. Those of an expression lie between its own before that.
    pub parsed: u32,
    pub vars: Vars,
    pub decls: List<Decl>,
    /// What is known of each pattern.
    pub pats: Vec<Taken>,
    /// Functions called.
    pub callees: Distinct,
    /// What loops go over, if not over plain ranges.
    pub heads: Vec<Head>,
    /// Some call changes a value through a reference that is passed on, which no
    /// node flag shows.
    pub passes_mut: bool,
    /// The first reference to a Vec or String that turns into one to a slice or text, or NONE.
    pub turned: u32,
    pub needs_flow: bool,
    /// Values that are no places but are changed, so that each needs a place of its own.
    pub changed: Vec<u32>,
    /// Values that must last for ever, as a reference to them outlives the place of a temporary value. `flow` decides that
    /// alone, and `lower` puts each of them into a table. Where they stand, as their numbers differ in copies, and
    /// whether that is a `&`, since a value and a reference to it may stand at the same place.
    pub lasting: Vec<(u32, u32, bool)>,
    /// Where a reference turns into one to a value of a type parameter: that is found behind it, also in a copy where the
    /// parameter is a `dyn`, of which a reference to anything with its trait could be made. And, with end and start
    /// exchanged, where a `deref` of the program is called to find a method, field or element: once for each call.
    pub behind: Vec<(u32, u32)>,
    /// Calls of functions with type parameters.
    pub calls: Vec<Called>,
    /// Constants of `impl` blocks and traits, with a type that has lifetimes: the node, and what a call would have.
    pub named: Vec<(u32, SymId, Vec<Tv>)>,
    pub inner: Vec<Inner>,
    /// See `Plan::ifs`, and how many closures were not looked at.
    pub ifs: Vec<(u32, [u32; 4])>,
    pub passed: u32,
    /// Assertions that two values are equal which a function of a trait compares: the node of each, and one of a call.
    pub asserts: Vec<(u32, u32)>,
    /// Types with lifetimes that are written in a body: the node, or `PATTERN` and the number of a pattern, what of it has
    /// the type, and the number of the type.
    pub says: Vec<(u32, u32, u32)>,
    /// Some reference is kept, so `flow` has to find out how long each one lasts.
    pub keeps: bool,
    /// Where closures keep more of a variable than in Rust.
    pub coarse: Vec<(u32, u32)>,
    /// Some pattern takes an array apart.
    pub splits: bool,
    /// Values of type `&mut dyn ..` that stay what they are, as nothing said which type is wanted.
    pub stay: Vec<u32>,
}

/// Symbols without repetitions, in the order in which they came. Beyond a few they are looked up in a set, because
/// a long `main` may call thousands, and a constant may need thousands of others.
#[derive(Clone, Default, Debug)]
pub struct Distinct {
    pub all: Vec<SymId>,
    /// A bit for each item of the program, and the other symbols.
    items: Vec<u64>, met: std::collections::HashSet<SymId>,
}
impl Distinct {
    /// Was this one new?
    pub fn add(&mut self, sym: SymId) -> bool {
        if self.all.len() < 32 {
            if self.all.contains(&sym) { return false }
        } else {
            if self.items.is_empty() { for i in 0..self.all.len() { self.meet(self.all[i]); } }
            if !self.meet(sym) { return false }
        }
        self.all.push(sym);
        true
    }
    /// Add all of a list without repetitions. In a long chain of constants, each has all that the one before it has and
    /// little else, so a long list is taken over as it is.
    pub fn add_all(&mut self, more: &[SymId]) {
        if self.all.len() > 4 || more.len() < 32 { for s in more { self.add(*s); } return }
        let old = std::mem::replace(&mut self.all, more.to_vec());
        self.all.extend(old.iter().filter(|s| !more.contains(s)));
    }
    fn meet(&mut self, sym: SymId) -> bool {
        let (at, bit) = (sym.0 as usize / 64, 1 << (sym.0 % 64));
        if at > 1 << 14 { if self.items.is_empty() { self.items.push(0) } return self.met.insert(sym) }
        if at >= self.items.len() { self.items.resize(at + 1, 0) }
        let new = self.items[at] & bit == 0;
        self.items[at] |= bit;
        new
    }
}

impl Checked {
    /// Final type of a node; `!` counts as unit.
    #[inline]
    pub fn ty(&self, node: u32) -> Tv { self.vars.settle(self.tys[node as usize]) }
    /// Is it a call that never comes back?
    #[inline]
    pub fn never(&self, node: u32, n: &Node) -> bool { matches!(n.kind, K::Call | K::Method | K::Invoke) && self.vars.find(self.tys[node as usize]) == NEVER }
}

pub struct Checker<'p, 'a, 's> {
    p: &'p mut Parser<'a>,
    tt: &'p mut Types<'s>,
    sigs: &'s Sigs,
    ret: Tv,
    /// This function is itself a test.
    /// Where new declarations of variables stand in a constant expression.
    is_const: bool,
    c: Checked,
    /// The variables of what is around it, if this is a constant in the middle of something.
    outer: (Vars, Vec<crate::traits::Want>, usize),
    /// Declarations in scope, innermost last.
    scope: List<u32>,
    loops: List<Loop>,
    /// Where one of several values already turned into another reference, by the first of the values, see `lower_all`.
    bent: Vec<u32>,
    diverges: bool,
    /// Something in the current expression needs more than one block, which the
    /// parser could not see. Becomes the flag `CF`.
    heavy: bool,
    /// Something in the current block must be freed.
    owning: bool,
    /// Expressions with these numbers must have just the type that is wanted.
    exact: (u32, u32),
    /// The arguments of the next call become pointers: they must have just the type that is wanted, or a
    /// `Vec` would be taken for its elements.
    pointers: bool,
    /// A `&` that only the call or operator needs that it stands beside.
    brief: u32,
    /// A `*p` whose address is only taken.
    no_read: u32,
    lits: List<u32>,
    /// Negations whose operand's type was not yet known.
    negs: Vec<u32>,
    casts: Vec<u32>,
    /// Trait selection for an explicit object cast follows numeric fallback.
    casting: bool,
    /// `NAME(..)` or `Type::NAME(..)`, where that is a constant or a static: a function may be in it.
    in_constant: bool,
    cast_wants: Vec<Want>,
    /// `x as &mut T`
    said: Vec<u32>,
    /// What types must have that were not yet known, and where to report it.
    waits: Vec<(Wait, (u32, u32), Tv)>,
    /// Constants of types of which something was not known yet.
    unsettled: Vec<(u32, call::Callee<'s>, (u32, u32))>,
    /// Calls of `concat` and `parse` on such: the node, the type of the elements or of the
    /// value, and that of the result or error.
    joins: Vec<(u32, Tv, Tv)>,
    /// Large enums: how often a variant of theirs was asked for by its name, and a table of those.
    ways: Vec<(SymId, u32, std::collections::HashMap<&'s [u8], usize>)>,
    /// All that can be known is, so numbers of any type get the usual one.
    last: bool,
    /// Methods with a result of which it was not known whether it holds a reference.
    late: Vec<u32>,
    /// Operators with operands that nothing was known of yet, and the types of what they give.
    open: Vec<(u32, Tv)>,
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
    /// The pattern looked at is that of a `let` without `else`: `[a, b]` there says that the value is an array.
    must_fit: bool,
    /// Some name in it may change that part.
    by_mut: bool,
    /// Is the pattern being checked behind a `&` of a pattern?
    behind_and: bool,
    /// Has the arm of the pattern a guard?
    guarded: bool,
    spine: List<u32>,
    /// This function has type parameters of which only the bounds are known; or it is a copy of
    /// such a function, and this is what checking that found out.
    pub is_template: bool,
    pub plan: Option<&'p Plan>,
    /// What the plan calls the nodes that are made here, where the numbers may differ.
    keys: Vec<(u32, u32)>,
    /// Nodes that have been checked before what they stand in.
    ready: Vec<(u32, Node)>,
    /// The number of changes when the wants were looked at.
    seen: u32,
}

impl<'p, 'a, 's> Checker<'p, 'a, 's> {
    pub fn new(p: &'p mut Parser<'a>, tt: &'p mut Types<'s>, ret: Tv) -> Self {
        let n = p.nodes.len();
        if tt.sigs.defaults > 0 && !tt.frame.std { crate::defaults::fill_body(tt.sigs, &p.scope, &mut p.types) }
        let outer = (std::mem::replace(&mut tt.vars, Vars(List::with_room(16), vec![], Default::default(), Default::default())), std::mem::take(&mut tt.wants), tt.later.len());
        let pats = vec![Taken { ty: ERR, refs: 0 }; p.pats.len()];
        Checker {
            sigs: tt.sigs, p, tt, ret, is_const: false,
            c: Checked {
                tys: List::filled(ERR, n), parsed: n as u32, vars: Vars::default(), decls: List::with_room(16), pats, callees: Distinct::default(),
                heads: Vec::new(), passes_mut: false, turned: NONE, needs_flow: false, changed: Vec::new(), lasting: Vec::new(), behind: Vec::new(), keeps: false, coarse: Vec::new(), splits: false, named: Vec::new(), calls: Vec::new(), inner: Vec::new(), ifs: Vec::new(), passed: 0, asserts: Vec::new(), says: Vec::new(), stay: Vec::new(),
            },
            outer,
            scope: List::with_room(16),
            loops: List::with_room(4), bent: Vec::new(),
            diverges: false,
            heavy: false, owning: false, brief: NONE, no_read: NONE, exact: (0, 0), pointers: false,
            lits: List::with_room(16),
            negs: Vec::new(), casts: Vec::new(), casting: false, in_constant: false, cast_wants: Vec::new(), said: Vec::new(), waits: Vec::new(), unsettled: Vec::new(), joins: Vec::new(), ways: Vec::new(), last: false, late: Vec::new(), open: Vec::new(), arrays: Vec::new(), made: Vec::new(), covers: Vec::new(), ranges: Vec::new(), same: Vec::new(), by_ref: false, must_fit: false, by_mut: false, behind_and: false, guarded: false, spine: List::with_room(8), is_template: false, plan: None, keys: Vec::new(), ready: Vec::new(), seen: 0,
        }
    }

    pub fn done(mut self) -> Checked {
        self.tt.forget_open(self.outer.2);
        self.c.vars = std::mem::replace(&mut self.tt.vars, self.outer.0);
        self.tt.wants = self.outer.1;
        self.c
    }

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
    fn text(&self, (s, e): (u32, u32)) -> String { String::from_utf8_lossy(&self.p.piece(s, e)).into_owned() }
    /// A name that means nothing here, from which `modules::explain` sees why.
    fn unknown(&self, name @ [qs, qe, s, e, _]: [u32; NAME]) -> String {
        let (of, last) = self.real(name);
        if of.first().or(last.first()) == Some(&b'?') { return String::from_utf8_lossy(&if of.is_empty() { last.into_owned() } else { [&*of, b"::", &*last].concat() }).into_owned() }
        self.text((if qe == 0 || qe == IN_TYPES { s } else { qs }, e))
    }
    /// The modules, and the one or the block that this place in the text is in.
    fn home(&self, at: u32) -> Option<(&'s crate::modules::Modules, u16)> {
        let (m, home) = self.tt.modules()?;
        Some((m, self.p.homes.iter().filter(|h| (h.0..h.1).contains(&at)).max_by_key(|h| h.0).map_or(home, |h| h.2)))
    }
    /// What a path that is written at `at` means.
    fn here<'n>(&self, path: &'n str, at: u32, space: Space) -> std::borrow::Cow<'n, str> { match self.home(at) { Some((m, home)) => m.real(home, path, space), None => self.tt.real(path) } }
    fn show(&self, t: Tv) -> String { self.tt.show(&self.tt.vars, t) }

    // -------------------------------------------- Types

    fn typed(&self) -> consts::Typed<'_, 's> { consts::Typed { tys: &self.c.tys, vars: &self.tt.vars, tt: self.tt, wraps: None } }
    #[inline]
    fn res(&self, t: Tv) -> Tv { if self.tt.unsized_vars.get() { self.res_unsized(t) } else { self.tt.vars.find(t) } }
    /// What `&T` is may only show later.
    fn res_unsized(&self, t: Tv) -> Tv {
        let t = self.tt.vars.find(t);
        if let Some(Def { kind: Kind::Ref, elem, .. }) = self.tt.get(t) && self.tt.vars.find(elem) == STR { return REF_STR }
        t
    }
    fn new_var(&mut self, state: u32) -> Tv {
        let t = self.tt.new_var();
        if state != ANY { self.tt.vars.set(t, state) }
        t
    }
    // These are for resolved types.
    fn is_int_var(&self, t: Tv) -> bool { is_var(t) && self.tt.vars.state(t) == INT }
    fn is_int(&self, t: Tv) -> bool { is_int_ty(t) || self.is_int_var(t) }
    fn is_float(&self, t: Tv) -> bool { is_float_ty(t) || is_var(t) && self.tt.vars.state(t) == FLOAT }
    fn is_unknown(&self, t: Tv) -> bool { is_var(t) && self.tt.vars.state(t) <= ANY }
    /// Nothing is known of it so far.
    fn is_open_var(&self, t: Tv) -> bool { is_var(t) && self.tt.vars.state(t) == ANY }
    /// The same, or it is what never comes to be, of which something may still say more.
    fn may_follow(&self, t: Tv) -> bool { is_var(t) && matches!(self.tt.vars.state(t), ANY | ANY_NEVER) }
    fn is_big(&self, t: Tv) -> bool { t >= STRUCT }

    /// Make two types equal, if they can be.
    fn unify(&mut self, a: Tv, b: Tv) -> bool {
        self.tt.unify(a, b)
    }
    /// Require `node`, of type `found`, to have type `want`; `!` always does. References
    /// may turn into others, as in Rust.
    #[inline]
    fn coerce(&mut self, node: u32, found: Tv, want: Tv) -> bool {
        // Identical primitives need neither unification nor lifetime tracking.
        // Equal reference types still have to go through keep and refer.
        if found == want && found < PRIMS { return true }
        self.coerce_value(node, found, want)
    }
    fn coerce_value(&mut self, node: u32, found: Tv, want: Tv) -> bool {
        let (f, w) = (self.res(found), self.res(want));
        // Returning a recursive call does not constrain its own hidden type.
        if is_param(f) && let Some((of, env, i)) = &self.tt.param(f).hidden
            && let Some((this, own)) = &self.tt.checked && of == this
            && env.iter().zip(own).all(|(a, b)| self.tt.same(*a, *b))
            && self.tt.hiding.get(*i as usize).is_some_and(|&v| v == want || self.res(v) == w || !self.is_unknown(w) && self.tt.unify(v, w)) { return true }
        if self.tt.is_pointer(w) && self.tt.called_as(f).is_some() && (!self.tt.is_pointer(f) || !self.tt.same(f, w) && !self.is_exact(node)) { return self.point(node, f, w) }
        if f >= STRUCT && let (Some((b, x)), Some((c, o))) = (self.tt.owner(f), self.tt.owner(w)) && b == c && x != o && (!self.is_unknown(x) || self.is_put(node, b, x, o)) {
            if self.tt.is_object(o) { return self.become_object(node, w, x, o) }
            if let Some((x, o)) = self.cells(x, o) { return self.become_object(node, w, x, o) }
            if self.tt.kind(x) == Some(Kind::Array) && self.tt.kind(o) == Some(Kind::Slice) && self.fits(x, o) { self.wrap(node, K::Object, w); (self.c.needs_flow, self.heavy) = (true, true); return true }
        }
        if self.is_exact(node) && !self.unify(f, w) { self.mismatch(node, f, w, false); return false }
        if w >= DEF && f != NEVER && f != ERR && self.is_reference(w) {
            if self.is_unknown(f) { return self.unify(f, w) }
            self.keep(node, w);
            return self.refer(node, f, w, false);
        }
        if self.is_big(f) { self.keep(node, f) }
        if f == w || f == ERR || w == ERR { return true }
        if w == NEVER {
            // What only stands for a value that never comes is one of these.
            if is_var(f) && self.tt.vars.state(f) == ANY_NEVER { return self.unify(f, NEVER) }
            if self.is_unknown(f) { self.unknown_type(node) } else { self.mismatch(node, f, w, false) }
            return false;
        }
        if f == NEVER {
            if self.is_unknown(w) { self.tt.vars.set(w, ANY_NEVER) }
            return true;
        }
        if f >= DEF && is_var(w) { self.keep(node, f); self.stays(node, f) }
        if self.unify(f, w) { return true }
        self.to_other_pointer(node, f, w)
    }
    /// What fits only as a raw pointer to it, or not at all.
    #[cold]
    #[inline(never)]
    fn to_other_pointer(&mut self, node: u32, f: Tv, w: Tv) -> bool {
        if let Some((elem, mutable)) = self.tt.raw_pointer(w) {
            if self.tt.is_ref(f) && (!mutable || self.tt.kind(f) == Some(Kind::RefMut)) && self.unify(self.behind(f), elem) {
                self.lend_raw(node, f, elem, mutable);
                let mut at = node;
                while let n = self.node(at) && n.kind == K::Block && n.c != NONE { self.c.tys[at as usize] = w; at = n.c }
                self.wrap(at, K::Raw, w);
                self.p.nodes[at as usize] = self.pointer_op(self.node(at), special::PTR_CAST);
                return true
            }
            if !mutable && let Some((a, true)) = self.tt.raw_pointer(f) && self.unify(a, elem) {
                self.c.tys[node as usize] = w;
                return true
            }
        }
        self.mismatch(node, f, w, false);
        false
    }
    /// A reference of type `t` becomes a raw pointer to an `elem`: as in rustc, what a `&mut` leads to is
    /// borrowed again, by `&mut` for a `*mut`, and only until there is the pointer.
    #[cold]
    #[inline(never)]
    fn lend_raw(&mut self, node: u32, t: Tv, elem: Tv, mutable: bool) {
        if self.tt.kind(t) != Some(Kind::RefMut) { return }
        let lent = self.tt.def(if mutable { Kind::RefMut } else { Kind::Ref }, elem, 0);
        self.refer(node, t, lent, false);
    }
    /// What is in both, if a `RefCell<S>` can turn into a `RefCell<dyn Trait>`.
    #[cold]
    #[inline(never)]
    fn cells(&self, x: Tv, o: Tv) -> Option<(Tv, Tv)> { let (x, o) = (self.tt.in_cell(x)?, self.tt.in_cell(o)?); (self.tt.is_object(o) && !self.is_unknown(x) && !self.tt.same(x, o)).then_some((x, o)) }
    /// Is the node a call that puts a value into a new `Box` or the like? What that is has a size, so it is not the `dyn`
    /// that the context wants, also if it is not known yet.
    #[cold]
    #[inline(never)]
    fn is_put(&self, mut node: u32, owner: SymId, x: Tv, o: Tv) -> bool {
        if !self.is_open_var(x) || !self.tt.is_object(o) { return false }
        while let Node { kind: K::Block, c, .. } = self.node(node) && c != NONE { node = c }
        self.c.calls.iter().rev().find(|c| c.node == node).is_some_and(|c| crate::is_std(c.sym) && self.sigs.name(c.sym).strip_suffix("::new") == Some(self.sigs.name(owner)))
    }
    fn is_exact(&self, node: u32) -> bool { node >= self.exact.0 && node < self.exact.1 }
    fn is_reference(&self, t: Tv) -> bool { t == REF_STR || self.tt.is_ref(t) }

    /// The value of a node, if it is of a reference type, goes where it lasts longer than
    /// one call or operator.
    fn keep(&mut self, node: u32, t: Tv) {
        if !self.c.keeps && self.tt.holds(&self.tt.vars, t) && !self.is_fixed(node) { (self.c.keeps, self.c.needs_flow) = (true, true) }
    }
    /// The value of a node has its type from nothing else.
    fn stays(&mut self, mut node: u32, t: Tv) {
        if self.tt.kind(t) != Some(Kind::RefMut) || !self.tt.is_object(self.behind(t)) { return }
        loop {
            // `x as &mut dyn T` says it itself.
            if self.said.contains(&node) { return }
            self.c.stay.push(node);
            let n = self.node(node);
            if n.kind != K::Block || n.c == NONE { return }
            node = n.c;
        }
    }
    /// Is it surely text that lasts for ever, or something with only such references?
    fn is_fixed(&self, id: u32) -> bool {
        let n = self.node(id);
        let t = self.res(self.c.tys[id as usize]);
        let (text, part) = (t == REF_STR, |c: &Self, id: u32| !c.tt.holds(&c.tt.vars, c.res(c.c.tys[id as usize])) || c.is_fixed(id));
        match n.kind {
            K::Str | K::Nothing | K::Table => true,
            K::Tuple | K::Variant => (n.a..n.a + n.b).all(|i| part(self, self.p.extra[i as usize])),
            K::Match => (0..n.c).all(|i| self.is_fixed(self.p.extra[(n.b + 3 * i + 2) as usize])),
            K::Try => self.is_fixed(n.a),
            K::Block => n.c != NONE && self.is_fixed(n.c),
            K::If => n.c != NONE && self.is_fixed(n.b) && self.is_fixed(n.c),
            K::Path => n.c != NONE && (text || self.tt.is_compound(t)) && self.c.decls[n.c as usize].fixed,
            // Fields and elements hold only such.
            K::Field if self.tt.is_compound(self.behind(self.res(self.c.tys[n.a as usize]))) => self.is_fixed(n.a),
            // Those that a type says nothing of last for ever.
            K::Field if text && self.tt.as_struct(self.behind(self.res(self.c.tys[n.a as usize]))).is_some_and(|s| s.lives == 0) => true,
            K::Field | K::Index | K::Deref => text && self.is_fixed(n.a),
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
        let mut msg = format!("expected `{}`, found `{}`", self.show(want), self.show(found));
        if self.tt.called_as(want).is_some() && self.tt.called_as(found).is_some() && !self.tt.is_pointer(want) && !self.tt.is_pointer(found) { msg = "every function and every closure has a type of its own, so this is not of the same type as the one before; say what they have in common, as in `let f: fn(i32) -> i32 = ..`".into() }
        else if self.show(want) == self.show(found) && self.show(want).contains("impl ") { msg = format!("what each function hides as `{}` is a type of its own, also for each type that it is called with, so this is not the type before", self.show(want)) }
        else if self.show(want) == self.show(found) {
            let m = format!("`{}` for other lifetimes is not supported here; write a closure that calls it, as in `|x| f(x)`", self.show(want));
            return self.report("unsupported", (n.start, n.end), m, None);
        }
        let number = |t| is_int_ty(t) || is_float_ty(t);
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
            && let part = self.tt.parts_of(wanted.unwrap_or(Def { kind: Kind::Str, bulk: Bulk::ONE, elem: 0, len: 0 }))[0] && self.unify(found, part) {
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
        n.kind == K::Lit && n.op == NO_TY && self.p.raw(n.start, n.end).iter().all(|c| c.is_ascii_digit() || *c == b'_')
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
        if !self.p.uses.is_empty() && self.tt.modules().is_none() && !self.tt.frame.std { self.check_imports() }
        for (p, &ty) in h.params.iter().zip(params) {
            let i = self.declare(p.name, p.hash, ty, p.mutable, true);
            self.c.decls[i as usize].fixed = p.ty.is_literal();
            if p.wild { self.scope.pop(); }
            debug_assert_eq!(i as usize + 1, self.c.decls.len());
        }
        // A value of type `!` cannot be asked for: it has to come without that.
        let t = self.expr(body, if self.ret == NEVER { Exp::None } else { Exp::Has(self.ret) });
        if h.params.iter().any(|q| q.apart) { self.same_parameters(h, self.node(self.node(body).c).start) }
        let ret = self.ret;
        let b = self.node(body);
        // What is hidden and never made can be anything.
        if t == NEVER && self.is_unknown(self.res(ret)) { self.unify(ret, UNIT); }
        if b.c == NONE && t == UNIT && ret != UNIT {
            self.no_value(b);
        } else {
            self.coerce(body, t, ret);
        }
        if h.constant { self.extend(body, FOREVER) }
        self.finish();
        if h.constant { self.lent_for_ever() }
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

    /// Does an attribute allow a number here that does not fit its type?
    #[cold]
    fn may_cut(&self, id: u32) -> bool { self.p.allowed_at(id) & crate::certain::CUT != 0 }
    /// Check a constant expression that must have the type `ty`.
    pub fn constant(&mut self, e: u32, ty: Tv) {
        self.is_const = true;
        let t = self.expr(e, Exp::Has(ty));
        self.coerce(e, t, ty);
        self.extend(e, FOREVER);
        self.finish();
        self.lent_for_ever();
    }
    /// In a constant, a reference to a value that is made here may be kept for ever, for which `flow` must look.
    fn lent_for_ever(&mut self) {
        let odd = |n: &Node| n.kind == K::Ref && {
            let of = whole_of(self.p, n.a);
            !matches!(self.node(of).kind, K::Path | K::Str) && (n.op & FOREVER == 0 || self.tt.holds_cell(&self.tt.vars, self.res(self.c.tys[of as usize])))
        };
        if self.p.nodes.iter().any(odd) { (self.c.keeps, self.c.needs_flow) = (true, true) }
    }

    /// The body ends without the value it must return.
    #[cold]
    fn no_value(&mut self, b: Node) {
        if self.ret == ERR || self.is_unknown(self.ret) && self.unify(self.ret, UNIT) { return }
        let msg = format!("this function must return `{}`, but its body ends without a value", self.show(self.ret));
        let mut fix = None;
        if b.b > 0 {
            let last = self.p.extra[(b.a + b.b - 1) as usize];
            let n = self.node(last);
            let t = self.res(self.c.tys[last as usize]);
            let fits = t == self.ret || self.is_int_var(t) && is_int_ty(self.ret) || self.is_float(t) && self.is_float(self.ret);
            let rest = &self.p.raw(0, b.end)[n.end as usize..];
            if n.kind != K::Let && n.flags & SEMI != 0 && fits && rest.starts_with(b";") {
                fix = Some(Fix { description: "remove `;`".into(), start: n.end, end: n.end + 1, replacement: String::new() });
            }
        }
        self.report("missing-return", (b.end - 1, b.end), msg, fix);
    }

    /// Decide the casts to pointers that had to wait. Nothing but these says more of the types now.
    pub(super) fn pointer_casts(&mut self) {
        for id in std::mem::take(&mut self.casts) {
            let n = self.node(id);
            let (from, to) = (self.res(self.c.tys[n.a as usize]), self.res(self.c.tys[id as usize]));
            if n.op != BIG_TY && (n.op != NO_TY || self.tt.raw_pointer(to).is_none()) { self.casts.push(id); continue }
            // What nothing else says of a number has been decided by now.
            for t in [from, to] {
                let open = std::cell::RefCell::new(vec![]);
                self.tt.any(&self.tt.vars, t, &|t| { if is_var(t) && matches!(self.tt.vars.state(t), INT | FLOAT) { open.borrow_mut().push(t) } false });
                for v in open.into_inner() { let v = self.res(v); if is_var(v) { let t = if self.is_int_var(v) { I32 } else { F64 }; self.unify(v, t); } }
            }
            self.to_pointer(id, n, self.res(from), to);
            self.tt.changes.set(self.tt.changes.get() + 1);
        }
    }

    /// Checks that had to wait until every type was known.
    fn finish(&mut self) {
        self.settle_wants();
        if self.tt.unsized_vars.get() { self.sizes() }
        (self.last, self.tt.last) = (true, true);
        self.link();
        for id in std::mem::take(&mut self.late) { self.gives(id, self.c.tys[id as usize]) }
        for (id, c, at) in std::mem::take(&mut self.unsettled) {
            for t in &c.env { if let Some((n, usual)) = self.number_in(*t) { self.unify(n, usual); } }
            if self.p.diags.is_empty() && !self.tt.blocked { self.constant_of(id, &c, at); }
        }
        // After an error, a type that is still open may only be so because of it.
        let clean = self.p.diags.is_empty() && !self.tt.blocked;
        if !self.casts.is_empty() { self.pointer_casts() }
        for i in 0..self.casts.len() {
            let (id, mut n) = (self.casts[i], self.node(self.casts[i]));
            let from = self.res(self.c.tys[n.a as usize]);
            if n.op == NO_TY {
                let to = self.res(self.c.tys[id as usize]);
                if to == ERR { continue }
                if self.is_open_var(to) { if clean { self.unknown_type(id) } continue }
                let to = if self.is_int_var(to) { I32 } else if is_var(to) { F64 } else { to };
                if to >= PRIMS {
                    self.report("unsupported", (n.start, n.end), format!("`as _` is only supported where it makes a number; this makes `{}`, so write the target type explicitly", self.show(to)), None);
                    continue;
                }
                n.op = to as u8;
                self.p.nodes[id as usize].op = to as u8;
                self.heavy |= from >= STRUCT && !is_var(from);
            }
            if self.is_unknown(from) {
                if clean && self.tt.vars.state(from) == ANY { self.unknown_type(n.a) }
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
            if n.kind == K::Float {
                if self.res(self.c.tys[id as usize]) == F32 {
                    let text = self.p.piece(n.start, n.end);
                    let mut s = text.trim_ascii();
                    while let Some(r) = s.strip_prefix(b"(").and_then(|r| r.strip_suffix(b")")) {
                        s = r.trim_ascii();
                    }
                    match crate::lex::parse_f32(s) {
                        Ok(bits) => { let n = &mut self.p.nodes[id as usize]; n.a = bits; n.b = 0; }
                        Err(("literal-out-of-range", _)) if self.may_cut(id) => { let n = &mut self.p.nodes[id as usize]; n.a = f32::INFINITY.to_bits(); n.b = 0; }
                        Err((code, msg)) => self.report(code, self.span(id), msg, None),
                    }
                }
                continue;
            }
            let v = self.p.lit_value(*n);
            // Nothing is too large for i32 and larger types here.
            if v < 128 { continue }
            let mut t = self.res(self.c.tys[id as usize]);
            if !is_int_ty(t) {
                if t == ERR || !clean { continue }
                t = I32;
            }
            let (max, signed) = limit128(t);
            // `-2147483648` is fine although 2147483648 is not.
            if v > max.saturating_add((signed && n.flags & NEGLIT != 0) as u128) {
                if self.may_cut(id) {
                    // All that is read of it later is what its type has room for.
                    let [a, b, c] = self.p.store_big(if is_128_ty(t) { v } else { mask(t, v as u64) as u128 });
                    let n = &mut self.p.nodes[id as usize];
                    (n.a, n.b, n.c) = (a, b, c);
                    continue
                }
                let msg = format!("this number does not fit in `{}`", self.show(t));
                self.report("literal-out-of-range", self.span(id), msg, None);
            }
        }
        if !clean { return }
        for (wait, at, t) in std::mem::take(&mut self.waits) {
            // One that is still open is reported below.
            if !self.is_open(t) || matches!(wait, Wait::Error(..) | Wait::Pattern) { self.waited(wait, at, self.res(t)) }
        }
        for i in 0..self.arrays.len() {
            let id = self.arrays[i];
            let t = self.res(self.c.tys[id as usize]);
            if self.is_open(t) {
                self.report("unknown-type", self.span(id), "cannot tell the type of the elements; write it, as in `let v: Vec<i32> = ..;`".into(), None);
            } else if self.has_loose_part(t) {
                self.loose_part(id, t);
            } else if self.tt.is_too_big(&self.tt.vars, t) {
                self.report("unsupported", self.span(id), TOO_BIG.into(), None);
            }
        }
        for i in 0..self.made.len() {
            let id = self.made[i];
            let t = self.res(self.c.tys[id as usize]);
            if self.is_open(t) {
                let m = format!("cannot tell the whole type of this, only `{}`; write it, as in `let x: Option<i32> = None;`", self.show(t));
                self.report("unknown-type", self.span(id), m, None);
            } else if self.has_loose_part(t) {
                self.loose_part(id, t);
            } else if self.tt.is_too_big(&self.tt.vars, t) { self.report("unsupported", self.span(id), TOO_BIG.into(), None) }
        }
        let told = !self.p.diags.is_empty();
        for i in 0..self.c.decls.len() {
            let d = self.c.decls[i];
            let t = self.res(d.ty);
            if t >= DEF && self.tt.is_unsized(t) {
                self.report("unsized-value", (d.start, d.end), format!("a local variable cannot hold an unsized `{}`; use a reference", self.show(t)), None);
            } else if is_var(t) && self.tt.vars.state(t) == ANY || !told && self.is_open(t) {
                let msg = format!("cannot tell the type of `{}`; write it, as in `let {0}: i32;`", self.text((d.start, d.end)));
                self.report("unknown-type", (d.start, d.end), msg, None);
            }
        }
        for i in 0..if self.p.diags.is_empty() { self.c.calls.len() } else { 0 } {
            let (key, open) = { let c = &self.c.calls[i]; (c.key, c.env.iter().find(|t| self.is_open(**t)).copied()) };
            if open.is_some() {
                let at = self.span(key & (iterate::HEAD - 1));
                self.report("unknown-type", at, "cannot tell for which types this is called; write them, as in `f::<i32>()`".into(), None);
                break;
            }
            if self.plan.is_none() { self.check_called(i) }
        }
        if self.p.diags.is_empty() { self.cover() }
        if self.p.diags.is_empty() && self.plan.is_none() && !self.tt.frame.std && self.tt.is_strict() { self.well_formed() }
        if self.is_template || self.tt.custom_for_some() || !self.c.keeps && self.may_demand() { (self.c.keeps, self.c.needs_flow) = (true, true) }
    }

    /// May something that is named here demand more of a lifetime than that it lasts for a call? All that a function depends on
    /// is in these lists, or an edit of it would go unseen.
    fn may_demand(&self) -> bool {
        let loud = |s: &SymId| !self.sigs.is_quiet(*s);
        // Types that a parameter stands for may have references in them.
        self.c.calls.iter().any(|c| c.env.iter().any(|t| self.tt.holds(&self.tt.vars, self.res(*t))) || loud(&c.sym))
            || self.tt.uses.all.iter().any(loud) || self.tt.indirectly_used(loud) || self.c.callees.all.iter().any(loud)
    }

    /// The types of all that is written or made here keep the bounds of their declarations.
    #[cold]
    fn well_formed(&mut self) {
        let nodes = (0..self.c.tys.len()).map(|i| (self.c.tys[i], i as u32));
        let calls = self.c.calls.iter().flat_map(|c| c.env.iter().map(move |t| (*t, c.key & (iterate::HEAD - 1))));
        let mut all: Vec<(Tv, (u32, u32))> = self.c.decls.iter().map(|d| (d.ty, (d.start, d.end))).collect();
        all.extend(nodes.chain(calls).filter(|n| n.0 >= STRUCT).map(|(t, i)| (t, self.span(i))));
        let mut seen = std::collections::HashSet::new();
        for (t, at) in all {
            let t = self.res(t);
            if t >= STRUCT && seen.insert(t) && let Some(m) = self.tt.ill_formed(t) { return self.report("missing-trait", at, m, None) }
        }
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
            Wait::Order => self.has_order(at, t),
            Wait::Print(spec) => self.printable(at, t, &spec),
            Wait::Debug => self.debugged(at, t),
            Wait::Error(id, want) => self.same_error(id, at, t, want),
            Wait::Unlock => self.unlocked(at, t),
            Wait::Pattern if self.is_open(t) => self.report("unknown-type", at, "the type of what is looked for must be known here".into(), None),
            Wait::Pattern if t == CHAR || t == ERR || self.looks_for_text(t) => {}
            Wait::Pattern => self.report("unsupported", at, format!("that a `{}` is looked for is known only from later lines, which is not supported; say its type where it is made", self.show(t)), None),
        }
    }
    /// A `_` in a `let` stands for that. rustc refuses it for the guard of a lock, unless it is told not to.
    #[inline(never)]
    fn unlocked(&mut self, at: (u32, u32), t: Tv) {
        let mut t = self.res(t);
        if t < STRUCT && !is_var(t) || self.plan.is_some() || self.tt.frame.std { return }
        if self.is_open(t) { return self.waits.push((Wait::Unlock, at, t)) }
        if self.tt.kind(t) == Some(Kind::Result) { t = self.res(self.tt.parts(t, Kind::Result)[0]) }
        if !self.tt.as_struct(t).is_some_and(|s| crate::is_std(s.sym) && matches!(self.sigs.name(s.sym), "MutexGuard" | "RwLockReadGuard" | "RwLockWriteGuard")) { return }
        if self.p.lx.src.windows(14).any(|w| w == b"let_underscore") { return }
        self.report("unused-lock", at, "the lock is free again at once, because `_` keeps nothing; name it, as in `let _guard = ..`, or write `drop(..)` if that is what you want".into(), None);
    }

    /// Is part of this type still not known at all?
    fn is_open(&self, t: Tv) -> bool { self.tt.any(&self.tt.vars, t, &|t| is_var(t) && self.tt.vars.state(t) == ANY) }
    /// Is it too early to say what a value of this type can do? A bound as in `impl<T: Into<char>> Display for A<T>` may ask which number `T` is.
    fn is_early(&self, t: Tv) -> bool { self.is_open(t) || !self.last && self.tt.has_special() && self.tt.any(&self.tt.vars, t, &is_var) }
    /// The type in `t` that is the reason why it has not some property.
    fn blame(&self, t: Tv, has: impl Fn(&Types, &Vars, Tv) -> bool) -> Tv {
        let mut t = self.res(t);
        while t < STR && let Some(d) = self.tt.get(t) {
            let part = if d.kind.is_compound() { self.tt.parts_of(d).iter().find(|p| !has(self.tt, &self.tt.vars, **p)).copied() } else { Some(d.elem) };
            let Some(part) = part else { break };
            t = self.res(part);
        }
        t
    }

    #[cold]
    fn unknown_type(&mut self, n: u32) {
        let t = self.res(self.c.tys[n as usize]);
        if t == NEVER || is_var(t) && self.tt.vars.state(t) == ANY_NEVER {
            self.report("no-value", self.span(n), "this never produces a value, so it cannot be used here".into(), None);
        } else if t != ERR {
            self.report("unknown-type", self.span(n), "the type of this value must be known here".into(), None);
        }
    }

    fn declare(&mut self, name: (u32, u32), hash: u32, ty: Tv, mutable: bool, init: bool) -> u32 {
        // A parameter can be a pattern, whose names come later.
        let is_name = |s: &[u8]| s.iter().all(|c| *c == b'_' || *c >= 0x80 || c.is_ascii_alphanumeric()) && hash != crate::parse::HIDDEN;
        if self.sigs.any_consts() && !self.tt.frame.std && is_name(self.p.raw(name.0, name.1)) && let Some((_, Sig::Const(_))) = self.global([0, 0, name.0, name.1, hash]) {
            let m = format!("`{}` is a constant or static, so a variable cannot have this name", self.text(name));
            self.report("reserved-name", name, m, None);
        }
        if let Some(g) = self.tt.frame.of.and_then(|f| self.tt.generics_of(f)) && g.number(self.p.raw(name.0, name.1)).is_some() {
            self.report("reserved-name", name, format!("`{}` is a parameter that is a number, so a variable cannot have this name", self.text(name)), None);
        }
        let seen = !(self.sigs.any_values() || self.sigs.has_uses() || !self.p.uses.is_empty()) || self.tt.frame.std || self.is_variable(name, hash, ty, mutable);
        let i = self.c.decls.len() as u32;
        // One that stands for a whole pattern is as good as the value itself.
        let mutable = mutable || !self.p.raw(name.0, name.1).iter().all(|c| crate::lex::is_ident(*c));
        self.c.decls.push(Decl { start: name.0, end: name.1, hash, ty, mutable, init, mem: false, fixed: false });
        if seen { self.scope.push(i) }
        i
    }

    /// The innermost declaration of a name.
    #[inline]
    fn find(&self, start: u32, end: u32, hash: u32) -> Option<u32> {
        // A whole pattern, where that stands for the value.
        let name = self.p.raw(start, end);
        let i = self.scope.iter().rev().copied().find(|&i| {
            let d = &self.c.decls[i as usize];
            d.hash == hash && self.p.raw(d.start, d.end) == name && self.p.sees(start, d.start)
        })?;
        if self.p.uses.is_empty() && self.p.homes.is_empty() || !self.is_hidden(self.c.decls[i as usize].start, (start, end)) { Some(i) } else { None }
    }
    /// Does the name at `at` mean an item of a block around it, or what a `use` brings there, and not the variable
    /// that is declared at `decl`? Those hide a variable from outside of the block, wherever in it they stand.
    #[cold]
    #[inline(never)]
    fn is_hidden(&self, decl: u32, at: (u32, u32)) -> bool {
        let name = self.p.raw(at.0, at.1);
        let between = |from, to| (from..to).contains(&at.0) && !(from..to).contains(&decl);
        if let Some((m, _)) = self.tt.modules() { return std::str::from_utf8(name).is_ok_and(|name| self.p.homes.iter().any(|h| between(h.0, h.1) && m.named(h.2, name, Space::Value).is_some())) }
        let is_value = |s: &Sig| match s { Sig::Fn(_) | Sig::Const(_) => true, Sig::Struct(s) => s.variants.is_none() && s.form != crate::Form::Named, _ => false };
        self.p.uses.iter().filter(|u| between(u.from, u.to) && (u.is.name.is_empty() || u.is.name.as_bytes() == name)).any(|u| {
                let path = self.tt.real(&u.is.path);
                let has = |of: &str, v: &[u8]| matches!(self.tt.look(of), Some((_, Sig::Struct(s))) if s.variants.iter().flatten().any(|w| w.name.as_bytes() == v && w.form != crate::Form::Named));
                // A `*` after a module has been written out.
                if u.is.name.is_empty() { return has(&path, name) }
                if let Some((_, s)) = self.tt.look(&path) { return is_value(s) }
                let Some((of, last)) = path.rsplit_once("::") else { return false };
                // What the compiler itself knows is a function or constant if it is written like one.
                has(of, last.as_bytes()) || path.starts_with("std::") && !crate::names::is_module(&path) && (last.starts_with(|c: char| c.is_ascii_lowercase()) || !last.contains(|c: char| c.is_ascii_lowercase()))
            })
    }

    /// Block imports must resolve even if no expression mentions them.
    /// In files with modules, the table has done this.
    #[cold]
    fn check_imports(&mut self) {
        for u in &self.p.uses {
            let i = &u.is;
            let path = self.tt.real(&i.path);
            if path.starts_with("std::") && crate::names::exists(&path) { continue }
            let (of, part) = path.split_once("::").map_or((&*path, None), |(a, b)| (a, Some(b)));
            if let Some((sym, sig)) = self.tt.look(of) {
                self.tt.used(sym);
                if part.is_none() && !i.name.is_empty() { continue }
                if let Sig::Struct(s) = sig && let Some(v) = &s.variants
                    && part.is_none_or(|p| v.iter().any(|a| &*a.name == p)) { continue }
            } else if matches!(of, "Option" | "Result") && part.is_none_or(|p| matches!((of, p),
                ("Option", "Some" | "None") | ("Result", "Ok" | "Err"))) { continue }
            self.p.diags.push(crate::diag("unknown-path", i.at.0, i.at.1, format!("there is no `{path}` to import here")));
        }
    }

    fn block(&mut self, b: Node, exp: Exp) -> Tv {
        let base = self.scope.len();
        for i in b.a..b.a + b.b {
            // Nothing else is said of the function then.
            if self.tt.is_over() { break }
            let s = self.p.extra[i as usize];
            let n = self.node(s);
            if n.kind == K::Let {
                self.let_stmt(s, n);
            } else if n.kind == K::Bind {
                self.let_pattern(s, n);
            } else if n.flags & SEMI != 0 {
                // A reference may be a statement, though it is of no use.
                if n.kind == K::Ref { self.any(s, Exp::None); } else {
                    let t = self.expr(s, Exp::None);
                    // A discarded place moves even a mutable reference. Track it as
                    // for a binding, including the last expression of a block.
                    if matches!(n.kind, K::Path | K::Field | K::Index | K::Deref | K::Block)
                        && !self.c.keeps && self.tt.kind(self.res(t)) == Some(Kind::RefMut) {
                        self.keep(s, self.res(t));
                    }
                }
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
    fn written(&mut self, op: u8, i: u32) -> Option<Tv> { self.written_as(op, i, None, false) }
    /// `loose`: what it stands for may allow one without a size, which `sizes` finds out.
    fn written_as(&mut self, op: u8, i: u32, number: Option<Prim>, loose: bool) -> Option<Tv> {
        match op {
            NO_TY => None,
            ERR_TY => Some(ERR),
            BIG_TY => {
                let i = i as usize;
                let at = self.p.types[i].1;
                let owner = self.p.scope.owner.unwrap_or("");
                if self.p.types[i].0 == crate::Type::Open { return None }
                self.tt.open = (0..self.p.types[i].0.open()).map(|_| self.new_var(ANY)).collect();
                if self.says(i as u32) { (self.c.keeps, self.c.needs_flow) = (true, true) }
                let t = &self.p.types[i].0;
                let r = if loose { self.tt.loose_argument(t, number, owner, At::Fn) } else { self.tt.argument(t, number, owner, At::Fn) };
                if let Ok(t) = r && loose && t >= STRUCT && self.tt.is_unsized(t) { self.tt.unsized_vars.set(true) }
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
                self.stays(n.b, self.res(t));
                ty = if t == NEVER { self.new_var(ANY_NEVER) } else { t };
            }
            if ty >= STRUCT && n.flags & SEMI == 0 && self.tt.holds(&self.tt.vars, self.res(ty)) {
                self.extend(n.b, LASTS);
                if n.flags & WILD != 0 {
                    let all: Vec<Node> = self.p.nodes.iter().filter(|r| r.kind == K::Ref && n.start <= r.start && r.end <= n.end).copied().collect();
                    if let Some(r) = all.iter().find(|r| r.op & SOMETIMES != 0) { self.report("unsupported", (r.start, r.end), crate::flow::ONLY_SOMETIMES.into(), None) }
                    else if all.iter().any(|r| r.op & LASTS != 0) {
                        // It is made as for a variable, so that what it makes stays.
                        (self.c.keeps, self.c.needs_flow) = (true, true);
                        self.p.nodes[id as usize].flags |= HELD;
                        for r in all { self.fix_address(r.a) }
                    }
                }
            }
        } else {
            self.c.needs_flow = true;
            if ann.is_none() { ty = self.new_var(ANY) }
            self.owning |= self.tt.owns(&self.tt.vars, ty);
        }
        if n.flags & WILD != 0 { self.unlocked((name.0, name.1), ty); return }
        let d = self.declare(name, hash, ty, n.flags & MUT != 0, n.b != NONE);
        self.c.decls[d as usize].fixed = true;
        self.p.nodes[id as usize].c = d;
    }

    /// The value of a `let`: a temporary value that a `&` in it borrows lasts as long as the
    /// variable. `how`: LASTS, SOMETIMES if this is not evaluated whenever the `let` is, or FOREVER for a constant.
    fn extend(&mut self, id: u32, how: u8) {
        let n = self.node(id);
        let part = if how == FOREVER { how } else { SOMETIMES };
        match n.kind {
            K::Ref => {
                let mut of = n.a;
                while let K::Field | K::Index | K::Part | K::Deref = self.node(of).kind {
                    let node = self.node(of);
                    of = if node.kind == K::Deref && node.op == LENT { node.b } else { node.a };
                }
                if how == FOREVER && n.op & PASS_MUT != 0 && self.node(of).kind != K::Path && (of == n.a || !matches!(self.node(of).kind, K::Ref | K::Str)) {
                    self.report("mutable-constant", (n.start, n.end), "a constant cannot hold a `&mut` to a value that is made here; write `&`".into(), None);
                }
                self.p.nodes[id as usize].op |= if how == SOMETIMES && !self.tt.owns(&self.tt.vars, self.c.tys[of as usize]) { LASTS } else { how };
                if of == n.a || matches!(self.node(of).kind, K::Ref | K::Deref | K::Call) { self.extend(of, how) }
            }
            // A `*` that is not written stands before one that is.
            K::Deref if matches!(self.node(n.a).kind, K::Ref | K::Deref) && self.node(n.a).start == n.start => self.extend(n.a, how),
            K::Block if n.c != NONE => self.extend(n.c, how),
            K::Object => self.extend(n.a, how),
            // What became of `format_args!`.
            K::Call if n.b as usize >= NAME && let [_, _, s, e, _] = self.name_before(n.b) && self.p.raw(s, e) == b"__formed" => for i in 0..n.c { self.extend(self.p.extra[(n.b + i) as usize], how) },
            K::If if n.c != NONE => { self.extend(n.b, part); self.extend(n.c, part) }
            K::Match => for i in 0..n.c { self.extend(self.p.extra[(n.b + 3 * i + 2) as usize], part) },
            K::Tuple | K::Variant | K::Array if n.op != VEC => for i in n.a..n.a + n.b { self.extend(self.p.extra[i as usize], how) },
            K::Struct => for i in 0..n.b { self.extend(self.p.extra[(n.a + NAME as u32 + i * 4) as usize + 3], how) },
            _ => {}
        }
    }

    // -------------------------------------------- Expressions

    /// Check an expression used for its value, which may be a reference.
    #[inline(always)]
    fn expr(&mut self, id: u32, exp: Exp) -> Tv {
        let t = self.any(id, exp);
        if t >= STRUCT && self.tt.is_unsized(t) { return self.unsized_value(id, t, exp) }
        t
    }

    /// A slice or `str` used as if it were a value.
    #[cold]
    #[inline(never)]
    fn unsized_value(&mut self, id: u32, t: Tv, exp: Exp) -> Tv {
        let n = self.node(id);
        self.c.tys[id as usize] = ERR;
        let text = t == STR;
        if t < DEF {
            let m = format!("a `{}` has no fixed size, so it cannot be a value; borrow it with `&`", self.show(t));
            self.report("unsized-value", (n.start, n.end), m, Some(insert(n.start, "&", "borrow it")));
            return ERR;
        }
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
            let place = matches!(inner.kind, K::Path | K::Field | K::Index | K::Deref) && !self.tt.is_copy(&self.tt.vars, elem);
            let s = self.text((inner.start, inner.end));
            fix("use the value itself", if place { format!("{s}.clone()") } else { s })
        } else if let Some(star) = self.star_fix(id, t) {
            Some(star)
        } else if text {
            own(".to_string()")
        } else if slice && self.tt.get(elem).is_some_and(|d| self.tt.is_clone(&self.tt.vars, d.elem)) {
            own(".to_vec()")
        } else if simple && self.tt.is_clone(&self.tt.vars, elem) {
            own(".clone()")
        } else { None };
        self.report("type-mismatch", (n.start, n.end), format!("expected `{}`, found `{}`", self.show(want), self.show(t)), fix);
    }
    /// `*` before a variable that refers to something Copy.
    fn star_fix(&self, id: u32, t: Tv) -> Option<Fix> {
        let (n, elem) = (self.node(id), self.behind(t));
        let fine = n.kind == K::Path && self.tt.is_ref(t) && self.tt.is_copy(&self.tt.vars, elem) && !self.tt.is_unsized(elem);
        fine.then(|| insert(n.start, "*", "use what it refers to"))
    }

    /// An expression has the type `t`, which the program or the library declares or which has parts.
    fn met(&mut self, t: Tv) {
        self.tt.touch(t);
        if !self.owning { self.owning = self.tt.owns(&self.tt.vars, t) }
    }

    /// Check an expression that may also be a reference or a slice.
    fn any(&mut self, id: u32, exp: Exp) -> Tv {
        let n = self.node(id);
        if !self.joins.is_empty() { self.link() }
        if !self.tt.wants.is_empty() || !self.open.is_empty() { self.select() }
        // Half of all expressions need no more than this.
        if let K::Path | K::Lit = n.kind {
            let t = if n.kind == K::Path { self.path(id, n, exp) } else { self.number(id, n, exp) };
            if t >= STRUCT { self.met(t) }
            self.c.tys[id as usize] = t;
            return t;
        }
        let (outer, heavy) = (std::mem::replace(&mut self.diverges, false), std::mem::replace(&mut self.heavy, false));
        let t = match n.kind {
            K::Path | K::Lit => ERR,
            K::Done => self.found_done(id),
            K::Bool => BOOL,
            K::Char => CHAR,
            K::Str => REF_STR,
            K::Table => { let bytes = self.tt.def(Kind::Array, U8, n.b as u64); self.tt.def(Kind::Ref, bytes, 0) }
            K::Unit => UNIT,
            K::Float => {
                if n.op != NO_TY {
                    n.op as Tv
                } else {
                    self.lits.push(id);
                    match exp {
                        Exp::Has(t) | Exp::Cast(t) if is_float_ty(self.res(t)) => self.res(t),
                        _ => self.new_var(FLOAT),
                    }
                }
            }
            K::Err | K::Let | K::Bind | K::Const | K::Number | K::Make | K::Variant | K::Exit | K::Raw | K::Point | K::Object => ERR,
            K::Bin | K::Same | K::Concat => self.binary(id),
            K::Not | K::Neg => self.unary(id, n, exp),
            K::And | K::Or => self.logic(id),
            K::Cast => self.cast(id, n),
            K::Method => self.method(id, n, exp),
            K::Call => self.call(id, n, exp),
            K::Closure => self.closure(id, n, exp),
            K::Invoke => match self.call_by_name(n) { Some(call) => { self.p.nodes[id as usize] = call; self.call(id, call, exp) } None => self.invoke(id, n) },
            K::Assign | K::AssignOp => self.assign(id, n),
            K::Long => self.long(id, n, exp),
            K::Field => self.field(id, n),
            K::Index => self.index(id, n),
            K::Part => self.slice_part(id, n),
            K::Range => self.range_value(id, n, exp),
            K::Deref => self.deref(id, n),
            K::Ref => self.reference(id, n, exp),
            K::Struct => self.literal(id, n, exp),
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
            K::For => self.for_loop(id, n),
            K::Loop => self.loop_expr(n, exp),
            K::Break => self.break_expr(id, n),
            K::Continue => {
                match self.loop_of(n).map(|i| self.loops[i].kind) {
                    None => self.report("outside-loop", (n.start, n.end), "`continue` outside of a loop".into(), None),
                    Some(LoopKind::WhileCond) if n.op == 0 => self.jump_in_condition(n),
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
        if t >= STRUCT { self.met(t) }
        // What it owns is freed at its end, if it is there.
        if n.kind == K::Block { self.heavy |= self.owning }
        if is_128_ty(self.res(t)) || matches!(n.kind, K::Bin | K::AssignOp) && is_128_ty(self.behind(self.res(self.c.tys[n.a as usize]))) { self.heavy = true }
        if self.heavy { self.p.nodes[id as usize].flags |= CF }
        self.heavy |= heavy;
        self.c.tys[id as usize] = t;
        if t >= STRUCT && matches!(n.kind, K::Block | K::If | K::Match | K::Loop) { self.keep(id, self.res(t)) }
        t
    }

    fn number(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.lits.push(id);
        let hint = match exp { Exp::Cast(CHAR) => U8, Exp::Has(t) | Exp::Cast(t) => self.res(t), _ => ERR };
        if n.op != NO_TY { n.op as Tv } else if is_int_ty(hint) { hint } else { self.new_var(INT) }
    }

    fn path(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let Some(d) = self.find(n.a, n.b, n.c) else {
            if let Some(t) = self.parameter(id, n) { return t }
            if !self.tt.frame.std && let Some((sym, Sig::Const(_))) = self.global([0, 0, n.a, n.b, n.c]) {
                return self.named_constant(id, sym);
            }
            self.p.nodes[id as usize].c = NONE;
            let name = [0, 0, n.a, n.b, n.c];
            if let Some(t) = self.variant_name(id, n, name, [0; 2], exp) { return t }
            if !self.real(name).0.is_empty() { return self.long_name(id, n, name, [0; 2], exp) }
            return self.unknown_name(id, n, name, [0; 2], exp);
        };
        self.p.nodes[id as usize].c = d;
        let t = self.res(self.c.decls[d as usize].ty);
        self.c.needs_flow |= t >= STRUCT && !self.tt.is_copy(&self.tt.vars, t);
        t
    }

    /// The number of a parameter such as `const N: usize`. It is not known yet when the function is checked
    /// for all of them.
    fn parameter(&mut self, id: u32, n: Node) -> Option<Tv> {
        let g = self.tt.generics_of(self.tt.frame.of?)?;
        let i = g.number(self.p.src(n.a, n.b))?;
        self.set_constant(id, self.tt.number_of(self.tt.frame.env[i as usize]).unwrap_or(0));
        let is_open = self.tt.number_of(self.tt.frame.env[i as usize]).is_none();
        let n = &mut self.p.nodes[id as usize];
        (n.kind, n.op) = (K::Number, is_open as u8);
        g.numbers.iter().find(|n| n.0 == i).map(|n| n.1 as Tv)
    }
    /// Replace a node by the value of a constant.
    fn named_constant(&mut self, id: u32, sym: SymId) -> Tv {
        // Resolve the library constant's field names in its own scope.
        let outer = self.tt.frame.std;
        self.tt.frame.std = crate::is_std(sym);
        let v = self.tt.constant(sym);
        self.tt.frame.std = outer;
        if let (Ok((t, i)), Some(Sig::Const(c))) = (&v, self.sigs.signature(sym)) && c.place { return self.place_of(id, *t, *i, sym) }
        self.constant_is(id, v, sym)
    }
    /// A `static` of type `t` is what a reference to it leads to, so all rules for places behind a `&` hold.
    fn place_of(&mut self, id: u32, t: Tv, v: u64, sym: SymId) -> Tv {
        let value = match t {
            REF_STR => Tree::Text(self.tt.texts[v as usize].clone()).into(),
            UNIT => Tree::Parts(NONE, vec![]).into(),
            _ if is_single(t) => Tree::Bits(v).into(),
            _ => self.tt.trees[v as usize].clone(),
        };
        let shared = self.tt.holds_cell(&self.tt.vars, t);
        self.p.trees.push(if shared { Tree::Static(sym, value) } else { Tree::Link(value) }.into());
        let n = &mut self.p.nodes[id as usize];
        (n.kind, n.op, n.a, n.c) = (K::Table, 0, self.p.trees.len() as u32 - 1, NONE);
        if shared { n.op = 1 }
        (self.heavy, self.c.needs_flow) = (true, true);
        self.c.tys[id as usize] = self.tt.def(Kind::Ref, t, 0);
        self.wrap(id, K::Deref, t);
        t
    }
    /// A constant of a trait or `impl`. While nobody knows for which type that is, only its type is known.
    fn constant_of(&mut self, id: u32, c: &call::Callee<'s>, at: (u32, u32)) -> Tv {
        let (_, t) = self.signature(c, at);
        self.select();
        let has = |s: &Self, of: fn(Tv) -> bool| c.env.iter().any(|t| s.tt.any(&s.tt.vars, *t, &of));
        if has(self, is_var) {
            if self.last { self.report("unknown-type", at, "the types here must be known; write them, as in `<Vec<i32> as Trait>::NAME`".into(), None); return ERR }
            // What comes later may tell. Until then it is a value of that type.
            (self.heavy, self.c.needs_flow) = (true, true);
            self.unsettled.push((id, c.clone(), at));
            return t;
        }
        // The lifetimes in it are those that a function without parameters would give.
        if self.plan.is_none() && (!c.says.is_empty() || !self.sigs.is_quiet(c.sym) || self.tt.holds(&self.tt.vars, t)) {
            self.c.named.push((id, c.sym, c.env.clone()));
            (self.c.keeps, self.c.needs_flow) = (true, true);
            self.say(id, c.says.clone());
        }
        if has(self, is_param) {
            self.p.nodes[id as usize].c = c.sym.0;
            self.c.calls.push(call::Called { node: id, key: self.key_of(id), sym: c.sym, env: c.env.clone(), stars: 0, borrow: None });
            return t;
        }
        let env: Vec<Tv> = c.env.iter().map(|t| self.res(*t)).collect();
        let v = self.tt.value_of(c.sym, &env);
        self.constant_is(id, v, c.sym)
    }
    /// It is the constant `sym`.
    fn constant_is(&mut self, id: u32, value: Result<(Tv, u64), Trouble>, sym: SymId) -> Tv {
        match value {
            Ok((REF_STR, i)) => {
                self.p.strs.push(self.tt.texts[i as usize].clone());
                let n = &mut self.p.nodes[id as usize];
                (n.kind, n.a) = (K::Str, self.p.strs.len() as u32 - 1);
                REF_STR
            }
            Ok((t, i)) if is_128_ty(t) => {
                let bits = match &*self.tt.trees[i as usize] { consts::Tree::Bits128(v) => *v, _ => 0 };
                self.set_constant128(id, bits);
                t
            }
            Ok((t, i)) if t >= STRUCT => {
                self.p.trees.push(self.tt.trees[i as usize].clone());
                let n = &mut self.p.nodes[id as usize];
                (n.kind, n.op, n.a, n.c) = (K::Table, 0, self.p.trees.len() as u32 - 1, sym.0);
                self.heavy = true;
                t
            }
            Ok((UNIT, _)) => { self.p.nodes[id as usize].kind = K::Unit; UNIT }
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
        (n.kind, n.a, n.b, n.c) = (K::Const, bits as u32, (bits >> 32) as u32, 0);
    }
    fn set_constant128(&mut self, id: u32, bits: u128) {
        let [a, b, c] = self.p.store_big(bits);
        let n = &mut self.p.nodes[id as usize];
        (n.kind, n.a, n.b, n.c) = (K::Const, a, b, c);
    }

    #[cold]
    fn small_letter(&mut self, at: (u32, u32)) {
        self.report("unsupported", at, format!("the type `{}` needs a name that begins with a capital letter; rename it to start with an uppercase letter", self.text(at)), None);
    }
    #[cold]
    #[inline(never)]
    fn unknown_name(&mut self, id: u32, n: Node, path: [u32; NAME], typed: [u32; 2], exp: Exp) -> Tv {
        let at = (path[2], path[3]);
        let name = self.p.src(at.0, at.1);
        let prelude = |c: &Self| std::str::from_utf8(name).ok().filter(|n| crate::names::is_prelude(n)).and_then(|n| c.sigs.look(n, false)).filter(|f| matches!(f.1, Sig::Fn(_)));
        let own = |c: &Self| c.sigs.look(&String::from_utf8_lossy(name), true).filter(|f| matches!(f.1, Sig::Fn(_)));
        match if self.tt.frame.std { own(self) } else { self.global(path).or_else(|| prelude(self)) } {
            Some((_, Sig::Alias(_))) => { self.only_a_type("not-a-value", at); return ERR }
            // A value is only made of a name with a capital letter.
            Some((_, Sig::Struct(s))) if s.variants.is_none() && s.form != crate::Form::Named => {
                self.small_letter(at);
                return ERR;
            }
            Some((_, Sig::Struct(s))) => {
                let what = if s.variants.is_some() { "an enum; name one of its variants, as in `{0}::Name`" } else { "a struct; make a value of it with `{0} { .. }`" };
                let m = format!("`{}` is {}", self.text(at), what.replace("{0}", &self.text(at)));
                self.report("not-a-value", at, m, None);
                return ERR;
            }
            Some((_, Sig::Fn(f))) => return self.function_value(id, n, path, typed, f.params.len(), exp),
            Some(_) => {
                self.report("not-a-value", at, format!("`{}` is not a value", self.text(at)), None);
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
            self.p.raw(d.start, d.end)
        }).chain(self.sigs.names(|s| matches!(s, Sig::Const(_)))));
        let near = near.filter(|n| self.tt.is_near(n) || self.scope.iter().any(|&d| { let d = &self.c.decls[d as usize]; self.p.raw(d.start, d.end) == n.as_bytes() }));
        let msg = format!("there is no variable `{}` here", self.unknown(path));
        self.report("unknown-variable", at, msg, near.map(|s| use_instead(at, s)));
        ERR
    }

    /// What must stand before a field, constant or function of the type around
    /// this `impl`, if there is one of that name.
    fn inside(&self, name: &[u8], call: bool) -> Option<&'static str> {
        let owner = self.p.scope.owner?;
        let this = self.scope.iter().any(|&d| { let d = self.c.decls[d as usize]; self.p.raw(d.start, d.end) == b"self" });
        if let Some((_, Sig::Struct(s))) = self.sigs.lookup(owner) && this && !call && s.fields.iter().any(|f| f.name.as_bytes() == name) {
            return Some("self.");
        }
        match self.sigs.lookup(&format!("{owner}::{}", String::from_utf8_lossy(name)))? {
            (_, Sig::Fn(f)) if call && (this || !f.has_self) => Some(if f.has_self { "self." } else { "Self::" }),
            (_, Sig::Const(_)) if !call => Some("Self::"),
            _ => None,
        }
    }

    /// `(f)(x)`, as `$f($x)` in a macro is: the call `f(x)`, unless `f` is a variable or a constant.
    fn call_by_name(&mut self, n: Node) -> Option<Node> {
        let of = self.node(n.a);
        let (name, typed) = match of.kind {
            K::Path if self.find(of.a, of.b, of.c).is_none() => ([0, 0, of.a, of.b, of.c], [0; 2]),
            K::Long => { let at = of.a as usize + NAME; (self.name_before(at as u32), if of.op == TYPED { [self.p.extra[at], self.p.extra[at + 1]] } else { [0; 2] }) }
            _ => return None,
        };
        if matches!(self.global(name), Some((_, Sig::Const(_)))) || of.kind == K::Long && self.arity(name).is_some_and(|a| a.1) { return None }
        // What is left of the path is no variable, for which a closure around it would take it.
        if of.kind == K::Path { self.p.nodes[n.a as usize].c = NONE }
        let args = n.b as usize..(n.b + n.c) as usize;
        self.p.extra.extend(name);
        let at = self.p.extra.len() as u32;
        self.p.extra.extend_from_within(args);
        if typed[1] > 0 { self.p.extra.extend(typed) }
        Some(Node { kind: K::Call, op: if typed[1] > 0 { TYPED } else { 0 }, a: n.start, b: at, ..n })
    }

    /// Read the `Name` that ends just before `extra[at]`.
    fn name_before(&self, at: u32) -> [u32; NAME] {
        let mut name = [0; NAME];
        name.copy_from_slice(&self.p.extra[at as usize - NAME..at as usize]);
        name
    }

    /// `i32::MAX`, `std::f64::consts::PI` or `Point::ORIGIN`.
    fn long(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let path = self.name_before(n.a + NAME as u32);
        let at = n.a as usize + NAME;
        self.long_name(id, n, path, if n.op == TYPED { [self.p.extra[at], self.p.extra[at + 1]] } else { [0; 2] }, exp)
    }
    fn long_name(&mut self, id: u32, n: Node, path: [u32; NAME], typed: [u32; 2], exp: Exp) -> Tv {
        let [qs, qe, s, e, _] = path;
        // A name alone can stand for a path.
        let qs = if qe == 0 { s } else { qs };
        if let Some(t) = self.variant_name(id, n, path, typed, exp) { return t }
        let (qualifier, name) = self.real(path);
        let (qualifier, name) = (&*qualifier, &*name);
        if typed[1] > 0 && qualifier.is_empty() && qe == 0 { return self.unknown_name(id, n, path, typed, exp) }
        // An item in a module, or `crate::name`.
        if qualifier.is_empty() && qe != 0 && qe != IN_TYPES {
            if let Some((sym, Sig::Const(_))) = self.global(path) {
                if typed[1] > 0 { self.no_types(path) }
                return self.named_constant(id, sym);
            }
            return self.unknown_name(id, n, path, typed, exp);
        }
        if let Some(p) = self.planned(id) && self.sigs.function(p.sym).is_some_and(|f| f.is_constant()) {
            let env = p.env.iter().map(|t| self.tt.known(t)).collect();
            if let Some(f) = self.sigs.function(p.sym) { return self.constant_of(id, &call::Callee { sym: p.sym, f, env, says: vec![] }, (s, e)) }
        }
        // The module `std::char` has not all that the type has.
        let one = match qualifier.strip_prefix(b"std::") {
            Some(t) if prim(t).is_none() || crate::names::find(&format!("{}::{}", String::from_utf8_lossy(qualifier), String::from_utf8_lossy(name))).is_some() => t,
            _ => qualifier,
        };
        // What a number type has itself comes before what a trait gives it.
        let number = match self.p.types.get(qs as usize) {
            // `<T as Trait>` names the trait, whose type has no name here.
            Some((crate::Type::Assoc(a), _)) if qe == IN_TYPES && a.2.is_empty() => None,
            Some((crate::Type::Prim(_) | crate::Type::Assoc(_), _)) if qe == IN_TYPES => { let Some(t) = self.qualified(path) else { return ERR }; Some(t).filter(|t| *t < PRIMS) }
            _ => match self.number_type(one) {
                // `Self`, or a name that stands for one in another way.
                None if (name == b"BITS" || [I32, F64].iter().any(|t| consts::builtin(*t, name).is_some())) => { let Some(t) = self.qualified(path) else { return ERR }; Some(t).filter(|t| *t < PRIMS) }
                t => t.map(|t| t as Tv),
            },
        };
        let own = number.is_some_and(|t| name == b"BITS" && is_int_ty(t) || consts::builtin128(t, name).is_some());
        match self.arity(path).filter(|_| !own) {
            Some((_, true)) => return if let Some(c) = self.named_callee(path, typed) { self.constant_of(id, &c, (s, e)) } else { ERR },
            Some((count, _)) => return self.function_value(id, n, path, typed, count, exp),
            None => {}
        }
        if typed[1] > 0 { self.no_types(path) }
        if let Some(t) = number {
            if name == b"BITS" && is_int_ty(t) { self.set_constant(id, bits_of(t) as u64); return U32 }
            let Some(bits) = consts::builtin128(t, name) else {
                let m = format!("`{}` has no constant `{}` in Pon", self.show(t), self.text((s, e)));
                self.report("unsupported", (s, e), m, None);
                return ERR;
            };
            self.set_constant128(id, bits);
            return consts::float_number_type(name).filter(|_| is_float_ty(t)).unwrap_or(t);
        }
        if qualifier.starts_with(b"std::")
            && let (Ok(q), Ok(nm)) = (std::str::from_utf8(qualifier), std::str::from_utf8(name))
            && let Some(flat) = crate::names::find(&format!("{q}::{nm}"))
            && !flat.is_empty()
            && let Some((sym, Sig::Const(_))) = instance::std_item(flat)
        {
            return self.named_constant(id, sym);
        }
        if qualifier == b"std::f64::consts" {
            if let Some(v) = consts::of_f64(name) {
                self.set_constant(id, v.to_bits());
                return F64;
            }
            self.report("unsupported", (n.start, n.end), "there is no such constant".into(), None);
            return ERR;
        }
        if qualifier == b"std::f32::consts" {
            if let Some(v) = consts::of_f32(name) {
                self.set_constant(id, v.to_bits() as u64);
                return F32;
            }
            self.report("unsupported", (n.start, n.end), "there is no such constant".into(), None);
            return ERR;
        }
        // Only what the trait has can be meant by `<T as Trait>::NAME`.
        if qe == IN_TYPES && let Some((crate::Type::Assoc(a), _)) = self.p.types.get(qs as usize) && a.2.is_empty() && let Some(of) = a.1.clone() {
            match self.tt.trait_named(&of.name) {
                Err(e) => { self.trouble(self.before(path), e); }
                Ok(_) => self.report("unknown-constant", (s, e), format!("the trait `{}` has no constant `{}`", crate::names::shown(&of.name), self.text((s, e))), None),
            }
            return ERR;
        }
        let Some(t) = self.qualified(path) else { return ERR };
        match self.member(t, name) {
            Some((sym, Sig::Const(_))) => self.named_constant(id, sym),
            None if self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) => { self.no_variant(t, (s, e), (n.start, n.end)); ERR }
            _ => { self.no_member(t, (s, e), true); ERR }
        }
    }

    /// The type without a declaration that this names, itself or as an alias.
    fn number_type(&self, name: &[u8]) -> Option<Prim> {
        if let found @ Some(_) = prim(name) { return found }
        let mut is = self.sigs.lookup_hashed(name, crate::lex::hash(name))?.1;
        for _ in 0..8 {
            let Sig::Alias(a) = is else { return None };
            match &a.ty { crate::Type::Prim(p) => return Some(*p), t => is = self.sigs.lookup(crate::modules::name_in(t)?)?.1 }
        }
        None
    }

    /// The item of the file that a path names, if it is not a part of another.
    fn global(&self, path: [u32; NAME]) -> Option<(SymId, &'s Sig)> {
        if path[1] == 0 && self.p.uses.is_empty() && !self.sigs.has_uses() { return self.sigs.lookup_hashed(self.p.src(path[2], path[3]), path[4]) }
        let (of, name) = self.real(path);
        if of.is_empty() { self.sigs.lookup_hashed(&name, crate::lex::hash(&name)) } else { None }
    }
    /// The struct or enum named before `::`.
    fn qualifier(&mut self, at: (u32, u32)) -> Option<Tv> {
        let name = String::from_utf8_lossy(self.p.src(at.0, at.1));
        let r = match (&*name, self.p.scope.owner) {
            ("Self", _) if let Some(t) = &self.p.scope.this => self.tt.resolve(t, "", At::Fn),
            ("Self", Some(owner)) => self.tt.named(owner),
            ("Self", None) => Err(Trouble::Report("unknown-type", "`Self` is only allowed inside `impl`".into(), None)),
            (name, _) => {
                let real = self.here(name, at.0, Space::Type);
                // The module `std::f64`, which `use` brought, does not hide the type.
                self.tt.named(if real.strip_prefix("std::") == Some(name) && (prim(name.as_bytes()).is_some() || name == "str") { name } else { &real })
            }
        };
        r.map_err(|t| self.trouble(at, t)).ok()
    }

    /// Something declared in an `impl` block of a struct.
    fn member(&self, t: Tv, name: &[u8]) -> Option<(SymId, &'s Sig)> {
        let s = self.tt.as_struct(t).filter(|s| s.closure.is_none())?;
        let mut full = Vec::with_capacity(48);
        full.extend_from_slice(self.sigs.name(s.sym).as_bytes());
        full.extend_from_slice(b"::");
        full.extend_from_slice(name);
        if crate::is_std(s.sym) {
            return instance::std_item(std::str::from_utf8(&full).ok()?).filter(|(_, sig)| matches!(sig, Sig::Const(_)));
        }
        self.sigs.lookup_hashed(&full, crate::lex::hash(&full)).filter(|f| !self.tt.is_hidden(f.0))
    }

    #[cold]
    #[inline(never)]
    fn no_member(&mut self, t: Tv, at: (u32, u32), constant: bool) {
        if self.in_two_ways(t, self.p.src(at.0, at.1), at) { return }
        let owner = self.show(t);
        let what = if constant { "constant" } else { "function" };
        let shown = self.text(at);
        if let Some(to) = self.has_led(t, self.p.src(at.0, at.1)) {
            return self.report("unknown-function", at, format!("`{owner}` has no function `{shown}` itself, only what it leads to; {to}"), None);
        }
        if self.in_rust(t, &shown) {
            let m = if shown == "from" && self.tt.kind(t) == Some(Kind::Vec) {
                format!("`{shown}` through another name of a type with a lifetime in it is not supported; use `Vec::{shown}` and give the type on a `let` binding")
            } else if owner.starts_with("Option<") && matches!(&*shown, "None" | "Some")
                || owner.starts_with("Result<") && matches!(&*shown, "Ok" | "Err")
            {
                let call = if shown == "None" { "" } else { "(..)" };
                format!("{what} `{shown}` is not supported on `{owner}`; write `{shown}` directly and give the type on a `let` binding, as in `let x: {owner} = {shown}{call}`")
            } else {
                format!("{what} `{shown}` is not supported on `{owner}`")
            };
            return self.report("unsupported", at, m, None);
        }
        if let Some(of) = self.only_for(t, self.p.src(at.0, at.1)) {
            return self.report(if constant { "unknown-constant" } else { "unknown-function" }, at, format!("`{owner}` has no {what} `{shown}`; that is only there for `{of}`"), None);
        }
        let near = self.near_member(t, self.p.src(at.0, at.1), constant);
        if near.as_ref() == Some(&shown) { return self.private(t, at) }
        let m = format!("`{owner}` has no {what} `{}`", self.text(at));
        self.report(if constant { "unknown-constant" } else { "unknown-function" }, at, m, near.map(|s| use_instead(at, s)));
    }

    fn unary(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let t = self.any(n.a, exp);
        let mut t = self.res(t);
        // Unlike an operator with two sides, this must know the type here.
        if self.is_open_var(t) { self.select(); t = self.res(t) }
        self.unary_of(id, n, t)
    }
    fn unary_of(&mut self, id: u32, n: Node, mut t: Tv) -> Tv {
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Ref) {
            let behind = self.res(d.elem);
            // rustc finds out what this gives only after it chose a type for the number.
            if self.number_in(behind).is_some() && !self.last { return self.put_off(id) }
            if is_var(behind) {
                let star = self.star_fix(n.a, t);
                self.report("unsupported", (n.start, n.end), "the type of the number behind this reference is not known yet; write a `*` before it".into(), star);
                return ERR;
            }
            if behind < PRIMS { t = behind }
        }
        if self.is_unknown(t) {
            self.unknown_type(n.a);
            return ERR;
        }
        if t >= STRUCT && let Some(t) = self.overloaded_unary(id, n, t) { return t }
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
        if t == ERR || is_float_ty(t) || is_int_ty(t) && limit(t).1 { return t }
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

    /// The types of this operator's operands show later. Gives a type for the result.
    #[cold]
    fn put_off(&mut self, id: u32) -> Tv {
        let t = self.new_var(ANY);
        self.open.push((id, t));
        // It may turn out to be more than one instruction.
        self.heavy = true;
        t
    }
    /// Look again at operators that were put off. `all`: at every one, because nothing more will be known.
    fn look_again(&mut self, all: bool) {
        for (id, out) in std::mem::take(&mut self.open) {
            let n = self.node(id);
            let ty = |c: &Self, i: u32| c.res(c.c.tys[i as usize]);
            let l = ty(self, n.a);
            let mut r = if matches!(n.kind, K::Neg | K::Not) { l } else { ty(self, n.b) };
            // Nothing else can be added to a `String`.
            if l == STRING && n.op == 0 && self.is_open_var(r) && self.unify(r, REF_STR) { r = REF_STR }
            // What a number without a type gives is only known once it has one, not by what the result is used for.
            let both = self.number_in(l).is_some() && (self.number_in(r).is_some() || matches!(n.kind, K::Neg | K::Not)) || matches!(n.op, 8 | 9) && self.number_in(r).is_some();
            if !all && (self.may_follow(l) || self.may_follow(r) || both || self.is_undecided(n.op, l, r) || n.op < CMP && self.is_open_var(self.behind(l))
                || n.kind == K::Bin && n.op >= CMP && self.comparison_waits(l, r, n.op >= CMP + 2)
                || n.kind == K::AssertCmp && self.comparison_waits(l, r, false)
                || matches!(n.kind, K::Bin | K::AssertCmp | K::AssignOp) && self.number_waits(if n.kind == K::AssertCmp { CMP } else { n.op }, n.kind == K::AssignOp, l, r)) {
                self.open.push((id, out));
                continue;
            }
            let heavy = self.heavy;
            // The left side was not known, so nothing made a `&str` of the right one.
            if l == STRING && n.op == 0 && r != REF_STR && self.is_reference(r) {
                let m = format!("expected `&str`, found `{}`", self.show(r));
                self.report("type-mismatch", self.span(n.b), m, None);
                self.unify(out, ERR);
                continue
            }
            let t = match n.kind {
                K::Neg | K::Not => {
                    if let Some((t, default)) = self.number_in(l) { self.unify(t, default); }
                    self.unary_of(id, n, self.res(l))
                }
                K::AssertCmp => { self.assert_types(n, id, l, r); UNIT }
                K::Bin if self.may_follow(l) && l == r && n.op >= CMP => BOOL,
                K::Bin => self.operator(id, n.op, "", (n.start, n.end), (n.a, l), (n.b, r)),
                _ => { self.compound(id, n, l, r); continue }
            };
            self.heavy = heavy;
            if !self.unify(out, t) { self.mismatch(id, t, out, false) }
            self.tt.changes.set(self.tt.changes.get() + 1);
        }
    }

    /// Are lists compared with `==` whose elements could be of different types, as nothing is known of those of one?
    fn is_undecided(&self, op: u8, a: Tv, b: Tv) -> bool {
        if a < STRUCT || b < STRUCT || !(CMP..CMP + 2).contains(&op) { return false }
        let list = |mut t: Tv| {
            while t != REF_STR && self.tt.is_ref(t) { t = self.res(self.tt.get(t)?.elem) }
            self.tt.get(t).filter(|d| matches!(d.kind, Kind::Vec | Kind::Array | Kind::Slice)).map(|d| self.res(d.elem))
        };
        let (mut a, mut b) = (a, b);
        while let (Some(x), Some(y)) = (list(a), list(b)) {
            if self.is_unknown(x) && !self.is_unknown(y) || self.is_unknown(y) && x >= STRUCT && !self.is_unknown(x) { return true }
            (a, b) = (x, y);
        }
        false
    }

    /// If this is a number whose type is still open, or a reference to one, its variable and the type that it gets if nothing says more.
    fn number_in(&self, t: Tv) -> Option<(Tv, Tv)> {
        let mut t = self.res(t);
        while self.tt.is_ref(t) && t != REF_STR { t = self.res(self.tt.get(t)?.elem) }
        if self.is_int_var(t) { Some((t, I32)) } else if is_var(t) && self.is_float(t) { Some((t, F64)) } else { None }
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
            let r = self.right_operand(b.op, t, b.b);
            t = self.operator(m, b.op, "", (b.start, b.end), (b.a, t), (b.b, r));
            self.c.tys[m as usize] = t;
            // `any` does this only for the last.
            if self.heavy { self.p.nodes[m as usize].flags |= CF }
        }
        t
    }

    /// What stands right of an operator. If only one type can be compared with the left side, a call may need that to
    /// know what it gives, as in `x == s.parse()?`.
    fn right_operand(&mut self, op: u8, l: Tv, id: u32) -> Tv {
        let l = self.res(l);
        if op < CMP || l < STRUCT || !matches!(self.node(id).kind, K::Try | K::Method | K::Call) { return self.operand(id) }
        let r = self.new_var(ANY);
        let r = self.compared_with(l, r, op >= CMP + 2);
        if self.is_open(r) { return self.operand(id) }
        self.brief = id;
        let t = self.any(id, Exp::Has(r));
        // `?` leaves open whether there is any value.
        if is_var(self.res(t)) && self.is_unknown(self.res(t)) { self.unify(t, r); }
        t
    }

    /// What is compared with something of type `l`: if nothing is known of it, and `l` can only be compared with one
    /// type, it is that one.
    fn compared_with(&mut self, l: Tv, r: Tv, order: bool) -> Tv {
        if self.may_follow(r) && !self.is_open(l) && (is_param(l) || self.is_open_var(r) && self.tt.as_struct(l).is_some_and(|s| !s.object)) {
            let of = instance::known_sym(if order { Known::PartialOrd } else { Known::PartialEq } as usize);
            self.tt.ask(&Trait { of, args: vec![l, r] }, 0);
        }
        self.res(r)
    }

    /// A bound on the elements also decides a comparison behind matching
    /// references and lists. With several candidates leave the operand open
    /// for a later constraint, instead of assuming the two types are equal.
    fn comparison_waits(&mut self, mut l: Tv, mut r: Tv, order: bool) -> bool {
        if r < DEF && !self.is_open_var(r) { return false }
        let mut list = false;
        loop {
            if let (Some((_, x)), Some((_, y))) = (self.pointee(l), self.pointee(r)) {
                (l, r) = (x, y);
                continue;
            }
            if !order {
                let element = |t| {
                    let d = self.tt.get(t)?;
                    match d.kind {
                        Kind::Vec | Kind::Array | Kind::Slice => Some(self.res(d.elem)),
                        Kind::Ref | Kind::RefMut => self.tt.get(self.res(d.elem)).filter(|d| matches!(d.kind, Kind::Slice | Kind::Array)).map(|d| self.res(d.elem)),
                        _ => None,
                    }
                };
                if let (Some(x), Some(y)) = (element(l), element(r)) {
                    (l, r, list) = (x, y, true);
                    continue;
                }
            }
            break;
        }
        if list && self.is_open_var(l) && !self.last { return true }
        // A copy of a generic function no longer has the parameter's
        // bounds. Leave an unknown element beside a parameter to equates,
        // which diagnoses it in the template instead of failing in a copy.
        if !self.is_open_var(r) || list && is_param(l) { return false }
        if self.is_int_var(l) { l = I32 } else if is_var(l) && self.is_float(l) { l = F64 }
        let of = instance::known_sym(if order { Known::PartialOrd } else { Known::PartialEq } as usize);
        if self.tt.givens.iter().any(|g| g.of == of && self.tt.same(g.args[0], l)) {
            self.tt.ask(&Trait { of, args: vec![l, r] }, 0);
            return self.is_open_var(self.res(r));
        }
        // As with a direct comparison, a unique implementation for a
        // named element can tell us what an empty list contains.
        if list && self.tt.as_struct(l).is_some() && !self.is_open(l) && self.tt.boxed(l).is_none() {
            // With no implementation, let the operator report the missing
            // comparison on the element rather than an unknown list type.
            if matches!(self.tt.ask(&Trait { of, args: vec![l, r] }, 0), crate::traits::Answer::No) {
                self.unify(l, r);
            }
            return self.is_open_var(self.res(r));
        }
        if !self.sigs.has_impls() || !self.sigs.has_own_impl(of, self.tt.tests) { return false }
        if l >= PRIMS && self.tt.as_struct(l).is_none() && !matches!(self.tt.kind(l), Some(Kind::Tuple | Kind::Option | Kind::Result)) { return false }
        self.tt.other_comparison(&Trait { of, args: vec![l, r] })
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
        // Of numbers, everything is known.
        let mut late = false;
        if lt.max(rt) >= PRIMS {
            if self.may_follow(lt) || self.may_follow(rt) {
                if self.plan.is_some() { (lt, rt) = self.operands_planned(id, lt, rt) }
                if cmp { rt = self.compared_with(lt, rt, op >= CMP + 2) }
                else if self.may_follow(rt) && (is_param(lt) || !self.is_open(lt) && self.tt.as_struct(lt).is_some_and(|s| !s.object && s.closure.is_none())) { rt = self.only_operand(op, !eq.is_empty(), lt, rt) }
                // Nothing else is added to a `String`.
                else if lt == STRING && op == 0 && self.is_open_var(rt) { self.unify(rt, REF_STR); rt = REF_STR }
            }
            // The right side becomes a pointer as it would for a parameter.
            if cmp && rt >= STRUCT && rt != lt && self.tt.raw_pointer(lt).is_some() && (self.tt.is_ref(rt) || self.tt.raw_pointer(rt).is_some()) && self.coerce(r.0, rt, lt) { rt = self.res(lt) }
            // This may find out what stands on the right.
            let ambiguous = cmp && self.comparison_waits(lt, rt, op >= CMP + 2);
            if cmp && is_var(rt) { rt = self.res(rt) }
            if ambiguous && self.last { self.unknown_type(r.0); return BOOL }
            let ambiguous = ambiguous || eq.is_empty() && self.number_waits(op, false, lt, rt);
            late = ambiguous || !cmp && (self.is_open_var(self.behind(lt)) || lt != STRING && self.may_follow(rt)) || self.may_follow(lt) || self.is_open_var(rt) && !(cmp && lt < PRIMS) || self.is_undecided(op, lt, rt);
        }
        if late && ![lt, rt].iter().any(|t| *t == ERR || *t == NEVER) && eq.is_empty() && self.node(id).kind == K::Bin && !self.last {
            let t = self.put_off(id);
            if !cmp { return t }
            self.unify(t, BOOL);
            return BOOL;
        }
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
                // Only for a type parameter does anyone need this.
                self.p.nodes[id as usize].kind = K::Same;
                (self.heavy, self.c.needs_flow) = (true, true);
                return BOOL;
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
        if rt == NEVER || is_var(rt) && self.tt.vars.state(rt) == ANY_NEVER {
            let kind = match op {
                0 if lt == STRING => K::Concat,
                _ if op <= CMP + 1 && op >= CMP && self.tt.as_struct(lt).is_some() && self.tt.finds(lt, Known::PartialEq) => K::Same,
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
        if eq.is_empty() && let Some(t) = self.overloaded(id, op, false, l, r) { return Err(t) }
        // Arithmetic looks through a `&` to a number.
        for (side, t) in [(0, &mut lt), (1, &mut rt)] {
            if side == 0 && !eq.is_empty() { continue }
            if let Some(d) = self.tt.get(*t) && d.kind == Kind::Ref && self.res(d.elem) < STRUCT { *t = self.res(d.elem) }
        }
        if lt < STRUCT && rt < STRUCT { return Ok((lt, rt)) }
        let (node, t) = if lt >= STRUCT { (l.0, lt) } else { (r.0, rt) };
        let star = self.star_fix(node, t);
        self.bad_operand(&format!("{}{eq}", OPS[op as usize]), whole, t, star);
        err
    }

    /// Is it text of any kind, or a reference to some?
    fn is_text(&self, t: Tv) -> bool {
        let t = self.behind(t);
        matches!(self.tt.kind(t), Some(Kind::Str | Kind::RefStr | Kind::String))
    }

    /// Require a `&str` as the right side of `+`.
    fn text_operand(&mut self, node: u32, mut t: Tv) {
        while let Some((_, to)) = self.pointee(t) && self.is_reference(to) { self.star(node); t = to }
        if self.is_text(t) && t != STRING && t != STR { return }
        let mut inner = t;
        let has_ref = self.pointee(inner).is_some();
        while let Some((_, next)) = self.pointee(inner) { inner = next }
        let mut stepped = false;
        while let Some(next) = self.led_to(inner) { inner = next; stepped = true }
        if has_ref && stepped && (matches!(inner, STR | STRING) || self.is_open_var(inner)) {
            if self.refer(node, t, REF_STR, true) {
                let tail_ty = self.res(self.c.tys[self.tail(node) as usize]);
                let mut cur = node;
                while self.node(cur).kind == K::Block && self.node(cur).c != NONE {
                    self.c.tys[cur as usize] = tail_ty;
                    cur = self.node(cur).c;
                }
            }
            return;
        }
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

    /// True if `t` is a reference whose deref chain reaches `str` or `String` (for `&str < &String`/`&Cow`).
    fn derefs_to_str(&self, mut t: Tv) -> bool {
        if self.pointee(t).is_none() { return false }
        while let Some((_, next)) = self.pointee(t) { t = next }
        while let Some(inner) = self.tt.boxed(t).or_else(|| self.tt.shared_target(t)) { t = inner }
        matches!(t, STR | STRING)
    }

    /// `==` and the like on what are not two plain values. Ok(types) if they are
    /// numbers behind references.
    fn comparison(&mut self, id: u32, op: u8, whole: (u32, u32), mut l: (u32, Tv), mut r: (u32, Tv)) -> Result<(Tv, Tv), ()> {
        let (mut a, mut b) = (l.1, r.1);
        let order = op >= CMP + 2;
        // rustc would move the right one, and that is no use to anybody.
        if self.plan.is_none() && self.tt.boxed(self.res(b)).is_some_and(|t| self.tt.is_object(t)) && matches!(self.node(r.0).kind, K::Path | K::Field | K::Index | K::Deref | K::Part) {
            let m = format!("comparing would move the right `{}` out of its place; compare what is in them, as in `*a {} *b`", self.show(b), OPS[op as usize]);
            self.report("moved-value", whole, m, None);
            return Err(());
        }
        // Ordering `&str` with a reference that deref-coerces to `&str` (such as `&String` or `&Cow<str>`).
        if order && l.1 == REF_STR && r.1 != REF_STR && self.derefs_to_str(r.1) {
            if !self.refer(r.0, r.1, REF_STR, true) { return Err(()) }
            let tail_ty = self.res(self.c.tys[self.tail(r.0) as usize]);
            let mut cur = r.0;
            while self.node(cur).kind == K::Block && self.node(cur).c != NONE {
                self.c.tys[cur as usize] = tail_ty;
                cur = self.node(cur).c;
            }
            r.1 = self.res(self.c.tys[r.0 as usize]);
            self.p.nodes[id as usize].kind = K::Same;
            self.compares(l, r);
            self.heavy = true;
            return Err(());
        }
        while let (Some((x, s)), Some((y, t))) = (self.pointee(a), self.pointee(b)) {
            if order && x != y {
                self.report("type-mismatch", whole, "`&` and `&mut` references cannot be ordered; compare `*a` with `*b`".into(), None);
                return Err(());
            }
            (a, b) = (s, t);
            // One reference is enough.
            if self.is_reference(a) && self.is_reference(b) { self.star(l.0); self.star(r.0); (l.1, r.1) = (a, b) }
        }
        if b == NEVER { self.unknown_type(r.0); return Err(()) }
        if a < STRUCT && b < STRUCT { return Ok((a, b)) }
        let text = self.is_text(a) && self.is_text(b);
        // Types of a program itself may be compared with others.
        let own = |t: Tv| self.tt.as_struct(t).is_some() || is_param(t);
        if (own(a) || own(b)) && !self.unify(a, b) && self.overloaded_comparison(id, op, l, r, (a, b)) { return Err(()) }
        if if order && text { a == b } else if order { self.ordered(a, b) } else { self.equates(a, b, r.0) } {
            for t in [a, b] {
                let count = self.p.diags.len();
                if order && !text { self.has_order(whole, self.behind(t)) } else { self.equal(whole, self.behind(t)) }
                if self.p.diags.len() > count { return Err(()) }
            }
            self.p.nodes[id as usize].kind = K::Same;
            self.compares(l, r);
            self.heavy |= order;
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
            // In a list comparison neither an unconstrained number nor a
            // diverging element fixes the other. Rust defaults them separately.
            if is_var(a) && is_var(b) && matches!((self.tt.vars.state(a), self.tt.vars.state(b)),
                (ANY_NEVER, INT | FLOAT) | (INT | FLOAT, ANY_NEVER)) {
                self.unknown_type(node);
                return false;
            }
            // These containers compare only with their own type, even if
            // their contents (for example String) have other comparisons.
            if self.is_open_var(b) && (matches!(self.tt.kind(a), Some(Kind::Tuple | Kind::Option | Kind::Result)) || self.tt.boxed(a).is_some()) {
                return self.unify(a, b);
            }
            if self.is_unknown(a) && !self.is_unknown(b) || self.is_unknown(b) && a >= STRUCT && !self.is_unknown(a) {
                self.report("unknown-type", self.span(node), "the type of the elements cannot be told here; to test for nothing, use `.is_empty()`".into(), None);
                return false;
            }
            return self.unify(a, b);
        };
        if x.kind >= Kind::Fault || y.kind >= Kind::Fault { return self.unify(a, b) }
        // What a reference on one side only leads to.
        let ref_to = |c: &Self, d: Def, t: Tv| if t == REF_STR { Some(STR) } else if matches!(d.kind, Kind::Ref | Kind::RefMut) { Some(c.res(d.elem)) } else { None };
        // References are equal if what they lead to is.
        if let (Some(x), Some(y)) = (ref_to(self, x, a), ref_to(self, y, b)) { return self.equates(x, y, node) }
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
        if x.kind == Kind::Array && (y.kind == Kind::Vec || y.kind == Kind::Array && !self.unify(self.tt.len_type(x.len), self.tt.len_type(y.len))) { return false }
        self.equates(x.elem, y.elem, node)
    }

    /// The same for `<`, which wants equal types of lists too.
    fn ordered(&mut self, a: Tv, b: Tv) -> bool { self.tt.is_ref(a) == self.tt.is_ref(b) && self.unify(a, b) }
    /// Require that values of this type have an order.
    fn has_order(&mut self, at: (u32, u32), t: Tv) {
        if self.is_early(t) { return self.waits.push((Wait::Order, at, t)) }
        if self.tt.finds(t, Known::PartialOrd) { return }
        let of = self.blame(t, |tt, v, t| tt.has(v, t, Known::PartialOrd));
        let m = format!("`{}` has no order, because it does not derive `PartialOrd`", self.show(of));
        self.report("bad-operator", at, m, None);
    }
    /// Require that values of this type can be compared.
    fn equal(&mut self, at: (u32, u32), t: Tv) {
        if self.is_early(t) { return self.waits.push((Wait::Equal, at, t)) }
        if self.tt.finds(t, Known::PartialEq) { return }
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
        let long = |c: &Self, t: Tv| c.is_open(t) || !c.tt.is_flat(&c.tt.vars, t) || c.tt.custom(&c.tt.vars, t, Known::PartialEq) || c.tt.layout(&c.tt.vars, t).scalars > crate::lower::SHORT;
        self.heavy |= long(self, a) || long(self, b);
        // See `Flow::alike`.
        for (node, t) in [l, r] { if self.tt.any(&self.tt.vars, t, &|t| self.tt.kind(t) == Some(Kind::RefMut) || self.tt.as_struct(t).is_some_and(|s| s.lives > 0)) { self.keep(node, t) } }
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

    #[cold]
    #[inline(never)]
    fn pointer_op(&mut self, n: Node, op: u8) -> Node {
        if let Node { kind: K::Ref, a, .. } = self.node(n.a) { self.fix_address(a) }
        self.c.keeps = true;
        let b = self.p.extra.len() as u32;
        self.p.extra.push(n.a);
        self.heavy = true;
        self.c.needs_flow = true;
        Node { kind: K::Raw, op, b, c: 1, ..n }
    }

    /// `&raw const a` or `&raw mut a`
    #[cold]
    #[inline(never)]
    fn raw_borrow(&mut self, id: u32, n: Node) -> Tv {
        let of = self.node(n.a).a;
        let at = self.node(of);
        // This leads from one pointer to the next and reads nothing.
        if at.kind == K::Deref { self.no_read = of }
        let t = self.expr(n.a, Exp::None);
        let t = self.res(t);
        if t == ERR { return ERR }
        let mut base = of;
        while let n = self.node(base) && matches!(n.kind, K::Field | K::Index | K::Part) && (n.kind != K::Field || n.b != BOXED) && !self.is_reference(self.res(self.c.tys[n.a as usize])) { base = n.a }
        if !matches!(self.node(base).kind, K::Path | K::Field | K::Index | K::Part | K::Deref) {
            self.report("temporary-address", self.span(id), "cannot take the address of a temporary value".into(), None);
            return ERR
        }
        let elem = if t == REF_STR { STR } else { self.behind(t) };
        let name = if n.b != 0 { "RawMut" } else { "RawConst" };
        if self.tt.is_unsized(elem) {
            self.report("unsupported", self.span(id), format!("a raw pointer to `{}` is not supported", self.show(elem)), None);
            return ERR
        }
        self.p.nodes[id as usize] = self.pointer_op(n, special::PTR_CAST);
        let Some((sym, _)) = instance::std_item(name) else { return ERR };
        self.tt.with(sym, vec![elem]).unwrap_or(ERR)
    }

    fn cast(&mut self, id: u32, mut n: Node) -> Tv {
        if n.op == BIG_TY && let Some((ty, at)) = self.p.types.get(n.b as usize) && !ty.is_cast() {
            // Another name of a number is as good as the number.
            let at = *at;
            let to = self.written(BIG_TY, n.b).map_or(ERR, |t| self.res(t));
            n.op = if is_int_ty(to) || is_float_ty(to) || matches!(to, BOOL | CHAR) { to as u8 } else { ERR_TY };
            self.p.nodes[id as usize].op = n.op;
            if n.op == ERR_TY && to != ERR {
                let known = self.pointee(to).is_some() || self.tt.is_pointer(to) || self.tt.owner(to).is_some();
                let from = self.expr(n.a, Exp::Has(to));
                let from = self.res(from);
                // A value can be given the type that it has.
                let same = from == to || from == NEVER || self.tt.kind(to).is_some() && self.tt.kind(from) == self.tt.kind(to);
                if known { self.report("unsupported", at, format!("`as` with another name for `{}` is not supported; write that type itself", self.show(to)), None) }
                else if same { self.report("unsupported", at, format!("`as` with a type like `{}` is not supported; leave it out, or give the type in a `let`", self.show(to)), None) }
                else { self.report("bad-cast", at, "`as` only converts to numbers, bool and char".into(), None) }
                return ERR;
            }
        }
        if n.op == ERR_TY {
            self.expr(n.a, Exp::None);
            return ERR;
        }
        if n.op == RAW_TY { return self.raw_borrow(id, n) }
        if n.op == BIG_TY {
            let to = self.written(BIG_TY, n.b).unwrap_or(ERR);
            if let Some((elem, _)) = self.tt.raw_pointer(to) {
                let t = self.expr(n.a, Exp::Cast(USIZE));
                let t = self.res(t);
                // Rust looks at casts last. That matters if something is not known yet.
                if self.is_open_var(t) || self.is_unknown(elem) || self.tt.is_ref(t) && self.tt.any(&self.tt.vars, t, &is_var) { self.casts.push(id); }
                else { self.to_pointer(id, n, t, to) }
                if self.says(n.b) { self.say(id, vec![(says::WHOLE, n.b)]); }
                return to;
            }
            let plain = self.tt.owner(to).map(|o| o.1).or(self.pointee(to).map(|p| p.1)).is_some_and(|o| self.tt.object_in(o).is_none());
            // Rust looks at this cast last, so it says nothing of what is there: `&[1] as &[u8]` is one of an `&[i32; 1]`.
            let t = self.expr(n.a, if plain { Exp::None } else { Exp::Has(to) });
            let open = std::cell::RefCell::new(vec![]);
            if plain { self.tt.any(&self.tt.vars, t, &|t| { if is_var(t) && matches!(self.tt.vars.state(t), INT | FLOAT) { open.borrow_mut().push(t) } false }); }
            self.casting = true;
            self.coerce(n.a, t, to);
            self.casting = false;
            if open.into_inner().into_iter().any(|t| !matches!(self.res(t), I32 | F64)) {
                self.report("unsupported", (n.start, n.end), "`as` does not say here which numbers these are; write the type of one, as in `1u8`".into(), None);
            }
            // A diverging operand must retain its own type. In particular a
            // return has no address for the reference lowering to follow.
            if t == NEVER {
                self.p.nodes[id as usize] = Node { kind: K::Block, op: 0, a: 0, b: 0, c: n.a, ..n };
                return to;
            }
            // It is that value itself.
            if self.tt.kind(to) == Some(Kind::RefMut) { self.said.push(id) }
            self.p.nodes[id as usize] = Node { start: n.start, end: n.end, ..self.node(n.a) };
            self.renumber(n.a, id);
            if to >= STRUCT && self.says(n.b) {
                if matches!(self.node(id).kind, K::Path | K::Field | K::Index | K::Deref) { let tail = self.add(self.node(id)); self.c.tys[tail as usize] = self.c.tys[n.a as usize]; self.p.nodes[id as usize] = Node { kind: K::Block, op: 0, a: 0, b: 0, c: tail, flags: 0, ..n } }
                self.say(id, vec![(says::WHOLE, n.b)]);
            }
            return to;
        }
        if n.op == NO_TY {
            // What is done with the value says it, and that says nothing of what is converted: `260 as _` is an i32.
            self.expr(n.a, Exp::None);
            self.casts.push(id);
            return self.new_var(ANY);
        }
        let to = n.op as Tv;
        let from = self.expr(n.a, Exp::Cast(to));
        let from = self.res(from);
        // Only a u8 becomes a char, and what a number is may show later.
        let wait = to == CHAR && self.is_int_var(from);
        let of = self.node(n.a);
        if of.kind == K::Variant && is_int_ty(to) && let Some(s) = self.tt.as_struct(from) && self.tt.has_numbers(s)
            && s.custom & Known::Drop.bit() == 0 && let Some(v) = self.tt.variants_of(s).get(of.c as usize) {
            if is_128_ty(to) {
                let bits = if machine(self.tt.numbers_of(s)).is_signed() { v.number as i64 as i128 as u128 } else { v.number as u128 };
                self.set_constant128(id, bits);
            } else { self.set_constant(id, mask(to, v.number)) }
            return to;
        }
        // The numbers of an enum may need a choice.
        self.heavy |= from >= STRUCT;
        if self.is_unknown(from) || wait { self.casts.push(id) } else { self.cast_types(id, from, to) }
        to
    }

    #[cold]
    #[inline(never)]
    fn to_pointer(&mut self, id: u32, n: Node, from: Tv, to: Tv) {
        let Some((elem, mutable)) = self.tt.raw_pointer(to) else { return };
        let whole;
        if from == NEVER {
            self.p.nodes[id as usize] = Node { kind: K::Block, op: 0, a: 0, b: 0, c: n.a, ..n };
            return
        }
        if self.is_int(from) {
            if self.is_unknown(elem) { return self.unknown_type(id) }
            // Use the ordinary integer conversion, including truncation
            // from 128 bits and sign extension of negative offsets.
            if from != USIZE {
                self.wrap(n.a, K::Cast, USIZE);
                self.p.nodes[n.a as usize].op = USIZE as u8;
            }
        } else if self.tt.is_ref(from) && (!mutable || self.tt.kind(from) == Some(Kind::RefMut)) && {
            let to = self.behind(from);
            // To an array, or its first element. That goes by way of a `*mut` to the array.
            whole = self.tt.fits_type(to, elem);
            whole || self.tt.get(to).filter(|d| d.kind == Kind::Array).is_some_and(|d| self.unify(d.elem, elem))
        } {
            // The value of a block has left its place already.
            if self.node(n.a).kind != K::Block { self.lend_raw(n.a, from, self.behind(from), mutable || !whole) }
        } else if let Some((have, change)) = self.tt.raw_pointer(from) {
            if self.is_unknown(elem) && !(change >= mutable && self.unify(have, elem)) { return self.unknown_type(id) }
        } else if from != ERR {
            self.report("bad-cast", self.span(id), "expected a matching reference, a thin pointer or an integer".into(), None);
        }
        self.p.nodes[id as usize] = self.pointer_op(n, special::PTR_CAST);
    }

    fn cast_types(&mut self, id: u32, from: Tv, to: Tv) {
        if is_int_ty(to) && self.tt.raw_pointer(from).is_some() {
            let a = self.node(id).a;
            self.wrap(a, K::Raw, USIZE);
            self.p.nodes[a as usize] = self.pointer_op(self.node(a), special::PTR_CAST);
            return
        }
        if from == ERR || from == NEVER || from == to { return }
        let number = self.is_int(from) || self.is_float(from);
        if is_int_ty(to) && (number || from == BOOL || from == CHAR) || is_float_ty(to) && number { return }
        if to == CHAR && from == U8 { return }
        if let Some(s) = self.tt.as_struct(from) && self.tt.has_numbers(s) && is_int_ty(to) {
            if s.custom & Known::Drop.bit() == 0 { return }
            let n = self.node(id);
            return self.report("bad-cast", (n.start, n.end), format!("`{}` has a `drop`, so `as` cannot make a number of it", self.show(from)), None);
        }
        let n = self.node(id);
        if is_int_ty(to) && (self.tt.is_pointer(from) || self.c.inner.iter().any(|c| c.named && c.ty == from)) {
            return self.report("unsupported", (n.start, n.end), "casting a function address to an integer is not supported; there is no replacement".into(), None);
        }
        if let Some(star) = self.star_fix(n.a, from) {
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
            if n.kind == K::Field && (self.tt.is_ref(self.res(self.c.tys[id as usize])) || self.tt.boxed(self.res(self.c.tys[n.a as usize])).is_some()) { return None }
            match n.kind {
                // `*&x` is `x`.
                K::Deref if let of = &self.p.nodes[n.a as usize] && of.kind == K::Ref => id = of.a,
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

    /// The reference at this place gets an address of its own.
    fn keep_place(&mut self, id: u32) {
        let n = self.node(id);
        match n.kind {
            K::Path if n.c != NONE => self.c.decls[n.c as usize].mem = true,
            K::Field | K::Index => self.fix_address(n.a),
            _ => {}
        }
    }

    /// The type behind a reference, or the type itself.
    fn behind(&self, t: Tv) -> Tv {
        match self.tt.get(t) { Some(Def { kind: Kind::Ref | Kind::RefMut, elem, .. }) => self.res(elem), _ => t }
    }

    fn deref(&mut self, id: u32, n: Node) -> Tv {
        let t = self.any(n.a, Exp::None);
        let t = self.res(t);
        if let Some((elem, mutable)) = self.tt.raw_pointer(t) {
            if self.no_read != id && !self.p.unsafe_blocks.iter().any(|&(a, b)| a <= n.start && n.end <= b) {
                self.report("unsafe-operation", self.span(id), "dereferencing a raw pointer requires an unsafe block".into(), None);
            }
            let raw = self.pointer_op(n, special::PTR_REF);
            let child = self.add(raw);
            self.c.tys[child as usize] = self.tt.def(if mutable { Kind::RefMut } else { Kind::Ref }, elem, 0);
            self.p.nodes[id as usize].a = child;
            return elem;
        }
        if let Some(t) = self.tt.boxed(t) {
            self.p.nodes[id as usize] = Node { kind: K::Field, b: BOXED, c: NONE, ..n };
            self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
            return t;
        }
        if self.tt.is_ref(t) {
            let t = self.behind(t);
            self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
            return t;
        }
        if t == REF_STR { return STR }
        if let Some(target) = self.tt.shared_target(t).or_else(|| self.tt.own_target(t)).or_else(|| {
            // Unlike the transparent owners, this wrapper also exposes .0.
            self.tt.as_struct(t).filter(|s| instance::is_std(s.sym) && self.sigs.name(s.sym) == "AssertUnwindSafe")
                .map(|s| self.res(s.args[0]))
        }) {
            self.shared_deref(id, n.a, t, target);
            return target;
        }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        // The text or slice in it, which has no size.
        if t == STRING { return STR }
        if let Some(Def { kind: Kind::Vec, elem, .. }) = self.tt.get(t) { return self.tt.def(Kind::Slice, elem, 0) }
        if self.tt.custom_deref(t) {
            self.report("unsupported", (n.start, n.end), format!("dereferencing `{}` with a custom `Deref` implementation is not supported; import `std::ops::Deref` or `DerefMut` and call `.deref()` or `.deref_mut()` instead", self.show(t)), None);
            return ERR;
        }
        if t != ERR {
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
        // What it is itself, a `dyn` does not say.
        let object = to.filter(|t| self.tt.object_in(*t).is_some());
        let to = to.filter(|_| object.is_none());
        let exp = match to.map(|t| (t, self.tt.get(t))) {
            Some((_, Some(Def { kind: Kind::Slice, elem, .. }))) => if place { Exp::None } else { Exp::Elem(elem) },
            Some((t, _)) if t != STR => Exp::Has(t),
            _ => object.map_or(Exp::None, |o| self.about(n.a, o)),
        };
        let t = self.any(n.a, exp);
        let t = self.res(t);
        if t == ERR { return ERR }
        if n.op & PASS_MUT != 0 { self.will_change(n.a) }
        if t == STR {
            return if n.op & PASS_MUT != 0 { self.tt.def(Kind::RefMut, STR, 0) } else { REF_STR };
        }
        // What refers to a list or text leads straight to its memory, not to the variable.
        let direct = to.is_some_and(|w| if self.is_reference(t) { !self.is_reference(w) && !self.is_unknown(w) } else { self.tt.is_unsized(w) }) && !matches!(self.tt.kind(t), Some(Kind::Array));
        // An outer borrow may keep this reference even when the target needs fewer layers.
        if self.is_reference(t) { self.keep_place(n.a) } else if !direct && !brief { self.fix_address(n.a) }
        self.tt.def(if n.op & PASS_MUT != 0 { Kind::RefMut } else { Kind::Ref }, t, 0)
    }

    /// Follow references and smart pointers to the last smart pointer's target.
    fn unbox(&mut self, id: u32) -> Option<Tv> {
        let mut found = None;
        loop {
            let t = self.res(self.c.tys[id as usize]);
            let base = self.base_of(t);
            let Some(target) = self.tt.boxed(base).or_else(|| self.tt.shared_target(base)) else { break };
            if base == t { found = Some(target) }
            self.star(id);
        }
        found
    }
    /// Put a `*` before an expression, which is a reference or `Box`: its number is that of the whole then.
    fn star(&mut self, id: u32) {
        let (n, t) = (self.node(id), self.res(self.c.tys[id as usize]));
        if let Some(t) = self.tt.boxed(t) {
            self.wrap(id, K::Field, t);
            self.p.nodes[id as usize].b = BOXED;
            self.c.needs_flow = true;
            return;
        }
        if let Some(target) = self.tt.shared_target(t).or_else(|| self.tt.own_target(t)) {
            self.wrap(id, K::Deref, target);
            self.shared_deref(id, self.node(id).a, t, target);
            return;
        }
        // A parameter with a `Deref` may be text or a list in a copy.
        let to = match self.tt.get(t) { _ if matches!(t, REF_STR | STRING) => STR, Some(Def { kind: Kind::Vec, elem, .. }) => self.tt.def(Kind::Slice, elem, 0), _ => self.behind(t) };
        // `*&x`, if that keeps no temporary value.
        let mut of = n.a;
        while n.kind == K::Ref && let Node { kind: K::Field | K::Index | K::Deref, a, .. } | Node { kind: K::Ref, op: 0, a, .. } = self.node(of) { of = a }
        if n.kind == K::Ref && n.op & PASS_MUT == 0 && self.node(of).kind == K::Path && (to == REF_STR || self.tt.kind(to) == Some(Kind::Ref)) {
            self.p.nodes[id as usize] = self.node(n.a);
            self.renumber(n.a, id);
            return self.c.tys[id as usize] = self.c.tys[n.a as usize];
        }
        self.wrap(id, K::Deref, to);
    }
    /// An expression becomes the operand of a new one that takes its number.
    fn wrap(&mut self, id: u32, kind: K, t: Tv) {
        let (n, new) = (self.node(id), self.p.nodes.len() as u32);
        self.p.nodes.push(n);
        let before = self.c.tys[id as usize];
        self.c.tys.push(before);
        self.p.nodes[id as usize] = Node { kind, op: 0, flags: n.flags & CF, a: new, b: NONE, c: NONE, ..n };
        self.c.tys[id as usize] = t;
        self.renumber(id, new);
    }
    /// What stood at the node `id` is at `new` now.
    fn renumber(&mut self, id: u32, new: u32) {
        for list in [&mut self.late, &mut self.arrays, &mut self.made, &mut self.lits, &mut self.negs, &mut self.casts, &mut self.c.changed] { for i in list { if *i == id { *i = new } } }
        for (i, _) in &mut self.open { if *i == id { *i = new } }
        for (i, _) in &mut self.covers { if *i == id { *i = new } }
        for (i, ..) in &mut self.joins { if *i == id { *i = new } }
        for (w, ..) in &mut self.waits { if let Wait::Error(i, _) | Wait::Elements(i) = w && *i == id { *i = new } }
        for c in &mut self.c.calls { if c.node == id { c.node = new } }
        if self.node(new).kind == K::Closure { for c in self.c.inner.iter_mut().rev() { if c.node == id { c.node = new; break } } }
        for c in &mut self.c.named { if c.0 == id { c.0 = new } }
        for s in &mut self.c.says { if s.0 == id { s.0 = new } }
    }
    /// Of a reference to a reference, only the last is needed. Gives the type of what that leads to,
    /// or of the value itself.
    fn single(&mut self, id: u32) -> Tv {
        loop {
            let t = self.res(self.c.tys[id as usize]);
            let to = self.behind(t);
            if to == t || !self.is_reference(to) { return to }
            self.star(id);
        }
    }

    /// The same, and through smart pointers if they lead to text.
    fn single_text(&mut self, id: u32) -> Tv {
        let mut t = self.res(self.c.tys[id as usize]);
        loop {
            let base = self.base_of(t);
            t = match self.tt.boxed(base).or_else(|| self.tt.shared_target(base)) { Some(to) => to, None if base == t => break, None => base };
        }
        if self.is_text(t) { self.unbox(id); }
        self.single(id)
    }

    /// `v[a..b]`, which has no size.
    fn slice_part(&mut self, id: u32, n: Node) -> Tv {
        self.c.needs_flow = true;
        self.any(n.a, Exp::None);
        self.walk_to_index(id, n.a);
        let t = self.base_of(self.c.tys[n.a as usize]);
        if self.tt.as_struct(t).is_some() || is_param(t) {
            let range = self.add(Node { kind: K::Range, a: n.b, b: n.c, c: NONE, start: if n.b == NONE { n.start } else { self.node(n.b).start }, ..n });
            self.expr(range, Exp::None);
            self.single(n.a);
            return self.overloaded_index(id, n.a, range, t).unwrap_or_else(|| self.not_indexed(n, t));
        }
        for e in [n.b, n.c] {
            if e == NONE { continue }
            let t = self.expr(e, Exp::Has(USIZE));
            self.coerce(e, t, USIZE);
        }
        let t = self.single(n.a);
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
        self.any(n.a, Exp::None);
        // Already found to be what is in a `Box`.
        if n.c == NONE { return self.res(self.c.tys[id as usize]) }
        let name = self.p.src(n.b, n.c);
        let led = self.leads_on(n.a, (n.b, n.c)) && self.walk(n.a, (n.b, n.c), |c, t| {
            let count = c.tt.parts(t, Kind::Tuple).len();
            if count > 0 { std::str::from_utf8(name).is_ok_and(|s| s.parse::<usize>().is_ok_and(|i| i < count)) } else { c.tt.as_struct(t).is_some_and(|s| s.variants.is_none() && c.tt.field_named(s, name).is_some()) }
        });
        if !led && !(self.tt.frame.std && matches!(name, b"at" | b"data" | b"own" | b"of" | b"was" | b"text" | b"heap" | b"sift" | b"full")) { self.unbox(n.a); }
        let t = self.single(n.a);
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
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
            self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
            return t;
        }
        let Some(s) = self.tt.as_struct(t).filter(|s| s.variants.is_none()) else {
            let m = if t < DEF && t >= STRUCT { format!("`{}` is an enum, and which fields there are depends on the variant; use `match`", self.show(t)) } else { format!("`{}` has no fields", self.show(t)) };
            let groups = self.groups(t);
            let method = builtin::METHODS.iter().any(|m| m.on & groups != 0 && m.args.is_empty() && m.name.as_bytes() == name);
            self.report("unknown-field", (n.b, n.c), m, method.then(|| insert(n.c, "()", "call the method")));
            return ERR;
        };
        let Some(i) = self.tt.field_named(s, name) else {
            self.no_field(t, (n.b, n.c));
            return ERR;
        };
        let t = self.tt.fields_of(s)[i].ty;
        self.p.nodes[id as usize].b = i as u32;
        self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
        t
    }

    #[cold]
    fn private(&mut self, t: Tv, at: (u32, u32)) {
        let m = format!("`{}` of `{}` is private here; write `pub` before it, or use it in the module that it stands in", self.text(at), self.show(t));
        self.report("private", at, m, None);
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
        if self.tt.as_struct(t).is_some_and(|s| !crate::is_std(s.sym) && self.tt.fields_of(s).iter().any(|f| self.tt.is_private(f) && f.name.as_bytes() == name)) { return self.private(t, at) }
        let near = self.tt.as_struct(t).and_then(|s| suggest(name, self.tt.fields_of(s).iter().filter(|f| !self.tt.is_private(f)).map(|f| f.name.as_bytes())));
        self.report("unknown-field", at, format!("`{owner}` has no field `{}`", self.text(at)), near.map(|s| use_instead(at, s)));
    }
    /// What stands behind all references.
    fn base_of(&self, t: Tv) -> Tv { let mut t = self.res(t); while let Some((_, to)) = self.pointee(t) { t = to } t }
    #[cold]
    fn not_indexed(&mut self, n: Node, t: Tv) -> Tv {
        if t != ERR && !(n.kind == K::Index && self.index_waits(n, t)) { self.report("bad-operator", (n.start, n.end), format!("`{}` cannot be indexed like this", self.show(t)), None) }
        ERR
    }

    /// Go on from the value of `a[..]` until it has parts with numbers or an `Index`, for whatever type.
    fn walk_to_index(&mut self, id: u32, a: u32) {
        if self.leads_on(a, self.span(id)) && let Some((of, _)) = crate::instance::std_item("Index") && self.walk(a, self.span(id), |c, t| !c.tt.may_lead_on(t) || { let args = vec![t, c.tt.new_var()]; !matches!(c.tt.attempt(|tt| tt.ask(&Trait { of, args }, 0)), crate::traits::Answer::No) }) { return }
        self.unbox(a);
    }
    fn index(&mut self, id: u32, n: Node) -> Tv {
        self.any(n.a, Exp::None);
        let i = self.expr(n.b, Exp::None);
        self.walk_to_index(id, n.a);
        let (t, i) = (self.single(n.a), self.res(i));
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        if self.tt.as_struct(t).is_some() || is_param(t) || self.tt.as_struct(i).is_some() {
            if i == ERR { return ERR }
            if i == NEVER { self.unknown_type(n.b); return ERR }
            let t = self.base_of(t);
            if let Some(t) = self.overloaded_index(id, n.a, n.b, t) { return t }
            return self.not_indexed(n, t);
        }
        if self.is_text(t) {
            let m = "text cannot be indexed by a number, because characters have different lengths; use `.as_bytes()[i]`, or a range such as `[a..b]`";
            self.report("bad-operator", (n.start, n.end), m.into(), None);
            return ERR;
        }
        let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Array | Kind::Slice | Kind::Vec)) else { return self.not_indexed(n, t) };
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
        self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
        t
    }

    // -------------------------------------------- Struct and array values

    fn literal(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let name = self.name_before(n.a + NAME as u32);
        let at = (name[2], name[3]);
        let (t, way, from, count) = self.braces_of(name, exp);
        if n.c != NONE {
            let args = [0, 1].map(|i| self.p.extra[n.c as usize + i]);
            self.typed_braces(id, t, way, args, name);
        }
        self.type_bounds(t, at);
        self.say_type(id, name, way == NONE, t);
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
        if n.op & REST != 0 {
            let rest = self.p.extra[first as usize + n.b as usize * 4];
            let v = self.expr(rest, Exp::Has(t));
            if way != NONE { self.report("wrong-variant", at, "only the fields of a struct can come from `..`, not those of a variant; write every field".into(), None) }
            if t != ERR { self.coerce(rest, v, t); }
            if way == NONE && let Some(st) = self.tt.as_struct(t) && let Some(f) = self.tt.fields_of(st)[from as usize..].iter().zip(&seen).find(|f| !f.1 && self.tt.is_private(f.0)) {
                self.report("private", self.span(rest), format!("the field `{}` of `{}` is private, so it cannot be taken from another value here", f.0.name, self.show(t)), None);
            }
            self.c.needs_flow = true;
        } else if let Some(st) = self.tt.as_struct(t) && seen.contains(&false) {
            let fields = &self.tt.fields_of(st)[from as usize..];
            let missing: Vec<String> = fields.iter().zip(&seen).filter(|f| !f.1 && !self.tt.is_private(f.0)).map(|f| format!("`{}`", f.0.name)).collect();
            // A misspelt field is already reported.
            if n.b as usize <= seen.iter().filter(|s| **s).count() {
                let of = if way == NONE { self.show(t) } else { self.text(at) };
                self.report("missing-field", at, if missing.is_empty() { format!("the fields of `{of}` are private; make one with a function of it such as `new`") } else { format!("missing {} of `{of}`", missing.join(", ")) }, None);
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
        let wanted = self.wanted_elem(exp, kind);
        let mut elem = match wanted { Some(t) => t, None => self.new_var(ANY) };
        let open = self.is_open_var(self.res(elem));
        // The type of the first function, which the others are looked at with, also if there is a common one by then.
        let (mut like, mut apart) = (None, wanted.is_none());
        for i in n.a..n.a + n.b {
            let e = self.p.extra[i as usize];
            let t = self.expr(e, Exp::Has(like.unwrap_or(elem)));
            // Of a type that nothing is known of, only the list as a whole says what it is.
            let first = like.is_none() && open && self.is_unknown(self.res(elem)) && self.tt.called_as(self.res(t)).is_some();
            if first { elem = self.new_var(ANY); like = Some(t) }
            // The others may make it another reference.
            if i == n.a && n.b > 1 && open && wanted.is_some() && let f = self.res(t) && (self.is_reference(f) || self.tt.owner(f).is_some()) && self.is_unknown(self.res(elem)) { (elem, apart) = (self.new_var(ANY), true) }
            if !first && let Some(like) = like {
                let (f, w) = (self.res(t), self.res(elem));
                // A block is of the type that is wanted of it, and does not turn into another one.
                if self.node(e).kind == K::Block && f != NEVER { self.coerce(e, t, like); if f != self.res(like) { continue } }
                if !self.tt.is_pointer(w) && self.differ_as_functions(f, w) {
                    let before = self.p.extra[n.a as usize..i as usize].to_vec();
                    if let Some(to) = self.both_called(&before, &[e], f, w) { elem = to; continue }
                }
            }
            if apart && i > n.a {
                let (f, w) = (self.res(t), self.res(elem));
                if self.differ_as_references(f, w) {
                    let before = self.p.extra[n.a as usize..i as usize].to_vec();
                    elem = self.lower_all(&before, e, f, w);
                    continue;
                }
            }
            let block = self.node(e).kind == K::Block;
            if self.coerce(e, t, elem) && i > n.a && self.res(elem) >= STRUCT && !block { self.lives_alike(e, t, elem); }
        }
        self.heavy |= n.op == VEC;
        self.tt.def(kind, elem, if n.op == VEC { 0 } else { n.b as u64 })
    }

    fn repeat(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.arrays.push(id);
        let kind = if n.op == VEC { Kind::Vec } else { Kind::Array };
        let elem = match self.wanted_elem(exp, kind) { Some(t) => t, None => self.new_var(ANY) };
        let (value, count) = (self.node(n.a).kind, self.node(n.b).kind);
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
        self.repeated(id, n, (value, count), len, t);
        match len { Some(len) => self.tt.def(kind, elem, len), None => ERR }
    }

    /// One element is the value itself, and for none it is dropped. A constant is made anew for each.
    /// Whoever counts with a parameter must have a type that can be copied. `before`: what the nodes were.
    #[inline(never)]
    fn repeated(&mut self, id: u32, n: Node, before: (K, K), len: Option<u64>, t: Tv) {
        let fixed = !(before.1 == K::Path && self.node(n.b).kind == K::Number);
        if len == Some(1) && fixed {
            self.p.extra.push(n.a);
            let one = self.p.extra.len() as u32 - 1;
            let r = &mut self.p.nodes[id as usize];
            (r.kind, r.a, r.b) = (K::Array, one, 1);
        } else if !(len == Some(0) && fixed || self.is_constant(n.a, before.0)) { self.copied(self.span(n.a), t) }
    }
    /// Is this the name of a constant? `before`: what the node was before it was checked.
    fn is_constant(&self, id: u32, before: K) -> bool {
        matches!(before, K::Path | K::Long) && match self.node(id).kind {
            K::Table | K::Const | K::Unit | K::Str => true,
            _ => self.c.calls.last().is_some_and(|c| c.node == id && self.sigs.function(c.sym).is_some_and(|f| f.is_constant())),
        }
    }
    fn cloned(&mut self, at: (u32, u32), t: Tv) {
        if self.is_early(t) { return self.waits.push((Wait::Clone, at, t)) }
        if self.tt.finds(t, Known::Clone) { return self.kept_too(at, t, Known::Clone) }
        let m = format!("`vec![value; count]` clones the value, but `{}` does not derive `Clone`", self.show(t));
        self.report("not-clone", at, m, None);
    }
    /// What a closure keeps is known later.
    fn kept_too(&mut self, at: (u32, u32), t: Tv, k: Known) { if !self.tt.closures.is_empty() && self.tt.has_new_closure(t) { self.tt.copied.push((t, instance::known_sym(k as usize), at)) } }
    fn copied(&mut self, at: (u32, u32), t: Tv) {
        if self.is_early(t) { return self.waits.push((Wait::Copy, at, t)) }
        if self.tt.is_copy(&self.tt.vars, t) { return self.kept_too(at, t, Known::Copy) }
        let m = format!("`[value; count]` copies the value, but `{}` does not derive `Copy`", self.show(t));
        self.report("not-copy", at, m, None);
    }

    /// Check and evaluate the count in `[v; count]`, which sees no variables.
    fn repeat_count(&mut self, id: u32) -> Option<u64> {
        let n = self.node(id);
        if n.kind == K::Lit && n.op == NO_TY {
            self.c.tys[id as usize] = USIZE;
            return Some(closed_len(n.a as u64 | (n.b as u64) << 32));
        }
        if n.kind == K::Path && self.find(n.a, n.b, n.c).is_none() && let Some(t) = self.parameter(id, n) {
            self.c.tys[id as usize] = t;
            self.coerce(id, t, USIZE);
            let g = self.tt.generics_of(self.tt.frame.of?)?;
            return Some(self.tt.length(self.tt.frame.env[g.number(self.p.src(n.a, n.b))? as usize]));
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
                self.p.raw(v.start, v.end) == self.p.raw(d.start, d.end)
            });
            if let Some(i) = (before..self.p.diags.len()).find(|&i| hidden(&self.p.diags[i])) {
                let d = &mut self.p.diags[i];
                (d.code, d.fix) = ("not-constant", None);
                d.message = "the length of an array must be a constant, not a variable".into();
            }
            return None;
        }
        if self.c.tys[id as usize] == ERR { return None }
        match consts::eval(self.p, self.typed(), id) {
            Ok(v) => Some(closed_len(v)),
            Err((code, ..)) if code == "unsupported" && !self.is_template => {
                let owner = self.p.scope.owner.unwrap_or("");
                // An `unsafe` before a block is no part of it.
                let start = self.p.unsafe_blocks.iter().find(|u| u.1 == n.end && self.p.src(u.0, n.start).trim_ascii() == b"unsafe").map_or(n.start, |u| u.0);
                match consts::ran(self.tt, &String::from_utf8_lossy(self.p.raw(start, n.end)), USIZE, (owner, crate::instance::NOBODY)) {
                    Ok(v) => Some(closed_len(self.tt.keep_tree(USIZE, &v))),
                    Err((diags, t)) => {
                        for d in diags { self.report(d.code, (start + d.start, start + d.end), d.message, None) }
                        self.trouble((n.start, n.end), t);
                        None
                    }
                }
            }
            Err((code, at, msg)) => { self.report(code, at, msg, None); None }
        }
    }

    // -------------------------------------------- Calls

    fn method(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let [_, typed, s, e, _] = self.name_before(n.b);
        let writes = self.writes(n);
        let (name, at) = (if writes { b"write_fmt" } else { self.p.src(s, e) }, (s, e));
        if let Some((text, op)) = self.of_chars(n) {
            self.any(text, Exp::None);
            let t = self.single_text(text);
            if self.is_text(t) {
                let node = &mut self.p.nodes[id as usize];
                (node.a, node.op) = (text, op);
                return self.builtin_call(id, Node { a: text, ..n }, t, op, at);
            }
            self.set_aside(text);
        }
        let t = self.any(n.a, Exp::None);
        let mut t = self.res(t);
        // An earlier error agrees with any type. Probing methods on it would
        // invent a receiver and a result, even a variant of an unrelated enum.
        if t == ERR {
            for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
            return ERR;
        }
        // Rust looks through all that a reference, `Box` or `Rc` leads to for a method, so that must be known.
        if t >= STRUCT && !self.tt.frame.std && let to = self.behind(t) && (to != t && self.is_unknown(to) || self.tt.owner(to).is_some()) {
            let last = |c: &Self| { let mut t = t; while let Some(to) = c.pointee(t).map(|p| p.1).or_else(|| c.tt.owner(t).filter(|o| c.tt.sigs.name(o.0) != "Weak").map(|o| o.1)) { t = c.res(to) } t };
            if self.is_unknown(last(self)) { self.select() }
            if self.is_unknown(last(self)) { self.unknown_type(n.a); return ERR }
        }
        // The same for a raw pointer.
        if t >= STRUCT && !self.tt.frame.std {
            let end = |c: &Self| { let (mut t, mut raw) = (t, false); loop {
                let next = c.pointee(t).map(|p| p.1).or_else(|| c.tt.owner(t).filter(|o| c.tt.sigs.name(o.0) != "Weak").map(|o| o.1)).or_else(|| { let p = c.tt.raw_pointer(t)?; raw = true; Some(p.0) });
                let Some(to) = next else { return raw && c.is_unknown(t) };
                t = c.res(to)
            } };
            if end(self) { self.select() }
            if end(self) { self.unknown_type(n.a); return ERR }
        }
        // The template went on through a `Deref`, so what only the type of this copy has does not count.
        if self.plan.is_some_and(|p| p.behind.contains(&(e, s))) {
            self.walk(n.a, at, |_, _| true);
            t = self.res(self.c.tys[n.a as usize]);
        }
        if self.sigs.typed > 0 && let Some(t) = self.typed_method(id, n, t, exp) { return t }
        if self.is_generic(id, t, name) && let Some(t) = self.found_method(id, n, exp) { return t }
        // Most are of plain numbers, where there is not much to look for.
        if t < PRIMS && let Some(op) = builtin::find(name, self.groups(t)) && (op != builtin::INT_ABS || limit(t).1) {
            self.p.nodes[id as usize].op = op;
            if typed > 0 { self.no_types(self.name_before(n.b)) }
            return self.builtin_call(id, n, t, op, at);
        }
        // Cow has its own methods and Clone/ToOwned, which precede its target in method lookup.
        let on_cow = matches!(name, b"to_mut" | b"into_owned" | b"clone" | b"to_owned" | b"as_ref" | b"deref" | b"borrow")
            && self.tt.as_struct(self.base_of(t)).is_some_and(|s| instance::is_std(s.sym) && self.sigs.name(s.sym) == "Cow");
        // A type of the program that has no such method may lead to one that has it.
        if self.plan.is_none() && self.tt.may_lead() && let base = self.tt.last_target(t) && self.tt.may_lead_on(base) && !(matches!(name, b"clone" | b"to_owned") && base != t)
            && !self.member(base, name).is_some_and(|m| matches!(m.1, Sig::Fn(f) if f.has_self) && self.only_for(base, name).is_none()) && self.tt.custom_deref(base) {
            if let Some(t) = self.found_method(id, n, exp) { return t }
            if self.walk(n.a, at, |c, t| c.applies(t, name)) { t = self.res(self.c.tys[n.a as usize]) }
        }
        if !on_cow && let Some(inner) = self.unbox(n.a) { t = inner }
        // What these compare is the reference itself, if there is one behind it.
        let compares = matches!(name, b"eq" | b"ne" | b"lt" | b"le" | b"gt" | b"ge" | b"cmp" | b"partial_cmp") && self.is_reference(self.behind(t));
        if compares && self.tt.kind(t) == Some(Kind::RefMut) && let Some(t) = self.found_method(id, n, exp) { return t }
        if matches!(name, b"min" | b"max" | b"clamp") && let Some(t) = self.of_references(id, n, t, exp) { return t }
        while self.tt.kind(t) == Some(Kind::RefMut) && self.is_reference(self.behind(t)) { t = self.behind(t); self.star(n.a) }
        // The receiver of `clone` is a `&` to what is cloned, so of a `&&T` this gives a `&T`.
        if matches!(name, b"clone" | b"to_owned") && n.c == 0 && t != REF_STR && let to = self.behind(t) && to != t && (to == REF_STR || self.tt.kind(to) == Some(Kind::Ref)) {
            self.p.nodes[id as usize] = Node { kind: K::Deref, op: 0, a: n.a, b: NONE, c: NONE, ..n };
            return to;
        }
        // Of references to references, these compare what the outer ones lead to.
        if compares {
            // As long as Rust does not know which kind of number it is, it does not turn the argument into what is wanted.
            let mut inner = t;
            while let Some((_, to)) = self.pointee(inner) { inner = to }
            let arg = if is_var(inner) && name != b"cmp" && n.c == 1 { self.p.extra[n.b as usize] } else { NONE - 1 };
            let outer = std::mem::replace(&mut self.exact, (arg, arg + 1));
            let found = self.found_method(id, n, exp);
            self.exact = outer;
            if let Some(t) = found { return t }
        }
        let t = self.single(n.a);
        let whole = self.res(self.c.tys[n.a as usize]);
        if t == NEVER || self.is_unknown(t) {
            self.unknown_type(n.a);
        } else if let Some((sym, Sig::Fn(f))) = self.member(t, name) && f.has_self && !f.typed {
            if f.body.is_none() && self.tt.as_struct(t).is_some_and(|s| s.args.is_empty()) { return self.user_method(id, n, t, (sym, f)) }
            if let Some(t) = self.found_method(id, self.node(id), exp) { return t }
            self.no_method(t, name, at);
        } else if builtin::find(name, self.groups(t)).is_none() && !(name == b"clone" && self.tt.as_struct(t).is_some()) && let Some(t) = self.found_method(id, self.node(id), exp) {
            return t;
        } else if !self.is_built_in(n, t, name) && let Some(t) = self.found_method(id, self.node(id), exp) {
            return t;
        } else if writes {
            let m = if t == STRING { "to write to a `String`, bring in the trait for that: `use std::fmt::Write;`".to_string() } else { format!("a `{}` is nothing that can be written to", self.show(t)) };
            self.report("missing-trait", self.span(n.a), m, None);
        } else if let Some(op) = self.builtin(n, whole, t, name, at) {
            self.p.nodes[id as usize].op = op;
            if typed > 0 && op != builtin::PARSE { self.no_types(self.name_before(n.b)) }
            return self.builtin_call(id, n, t, op, at);
        }
        for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
        ERR
    }

    /// Two of what a reference to a reference leads to are references too. Decimals have no order.
    #[cold]
    #[inline(never)]
    fn of_references(&mut self, id: u32, n: Node, t: Tv, exp: Exp) -> Option<Tv> {
        let mut to = self.behind(t);
        if !self.is_reference(to) { return None }
        while self.tt.is_ref(to) { to = self.behind(to) }
        if self.is_float(to) { None } else { self.found_method(id, n, exp) }
    }
    /// Is this what `write!` stands for?
    fn writes(&self, n: Node) -> bool {
        n.c == 1 && matches!(self.node(self.p.extra[n.b as usize]), Node { kind: K::Print, op: print::ARGS, .. })
    }
    /// Does the compiler itself know how this method is done here? If not, there is one in the library: for elements
    /// that are no numbers or text, and for what is looked for in a text and is neither a `char` nor `&str`.
    fn is_built_in(&mut self, n: Node, t: Tv, name: &[u8]) -> bool {
        if let Some(op @ (builtin::SORT | builtin::SORT_UNSTABLE | builtin::BINARY_SEARCH | builtin::CONCAT | builtin::JOIN)) = builtin::find(name, self.groups(t)) && let Some(d) = self.tt.get(t) {
            let e = self.res(d.elem);
            let whole = matches!(op, builtin::CONCAT | builtin::JOIN);
            return self.is_open_var(e) || e == ERR || matches!(e, STRING | REF_STR) || whole && self.tt.holds_text(e) || !whole && (self.is_int(e) || matches!(e, BOOL | CHAR));
        }
        // Of references this is the one of the trait, which gives one of them. Decimals have their own.
        if matches!(name, b"min" | b"max" | b"clamp") && self.tt.is_ref(self.res(self.c.tys[n.a as usize])) && !self.is_float(t) { return false }
        if name == b"as_deref" && let &[value] = self.tt.parts(t, Kind::Option) { return self.tt.as_struct(self.res(value)).is_none() }
        if n.c == 1 && let Some(op) = builtin::find(name, self.groups(t)) && let Some(Arg::Place | Arg::Range) = builtin::METHODS[op as usize].args.first() {
            let a = self.p.extra[n.b as usize];
            if self.node(a).kind == K::Range { return true }
            let t = self.any(a, Exp::Has(USIZE));
            self.set_aside(a);
            return self.tt.as_struct(self.res(t)).is_none();
        }
        if n.c == 0 || !self.is_text(t) || builtin::find(name, self.groups(t)).is_none_or(|op| builtin::METHODS[op as usize].args.first() != Some(&Arg::Pattern)) { return true }
        self.is_plain_pattern(self.p.extra[n.b as usize])
    }
    /// Look at what is to be looked for, which then is ready.
    fn is_plain_pattern(&mut self, a: u32) -> bool {
        let t = self.any(a, Exp::None);
        let t = self.res(t);
        self.set_aside(a);
        t < PRIMS || t == ERR || t == NEVER || is_var(t) || self.is_text(t) || self.behind(t) < PRIMS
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

    #[cold]
    fn no_types(&mut self, name: [u32; NAME]) {
        let at = (name[2], name[3]);
        self.report("wrong-count", at, format!("`{}` has no type parameters", self.text(at)), None);
    }
    /// The arguments and result of a built-in method.
    fn builtin_call(&mut self, id: u32, n: Node, t: Tv, op: u8, at: (u32, u32)) -> Tv {
        let m = &builtin::METHODS[op as usize];
        if matches!(m.takes, builtin::Takes::Change | builtin::Takes::ChangeSlice) { self.will_change(n.a) }
        if m.on & builtin::HOLDER != 0 && matches!(self.tt.kind(t), Some(Kind::Option | Kind::Result)) { return self.holder_call(id, n, t, op, at) }
        let list = m.on & (builtin::VEC | SLICE) != 0 && op != CLONE;
        let elem = if list { self.tt.get(t).map_or(ERR, |d| self.res(d.elem)) } else { ERR };
        if t >= STRUCT { self.c.needs_flow |= t != REF_STR }
        // An array must be in memory where it is treated as a slice.
        if list && op != builtin::LEN && op != builtin::IS_EMPTY { self.needs_address(n.a) }
        let long = m.on & (builtin::VEC | builtin::STRING | TEXT | SLICE) != 0 && !matches!(op, builtin::LEN | builtin::IS_EMPTY | CLONE);
        self.heavy |= long || op > builtin::IS_ALPHANUMERIC || op == builtin::TO_DIGIT || op == CLONE && !self.tt.is_copy(&self.tt.vars, t);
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
            if arg == Arg::Text || want >= DEF && self.tt.is_ref(want) {
                self.argument(a, want);
                // It is kept.
                let m = self.node(a);
                if matches!(arg, Arg::Elem | Arg::Same) && m.kind == K::Ref && !self.tt.is_unsized(self.behind(want)) { self.fix_address(m.a) }
                continue;
            }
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
            Needs::Clone if !self.tt.finds(t, Known::Clone) => ("not-clone", "it does not derive `Clone`"),
            Needs::Copy if !self.tt.is_copy(&self.tt.vars, t) => ("not-copy", "it does not derive `Copy`"),
            Needs::Equal if !self.tt.finds(t, Known::PartialEq) => ("bad-operator", "it does not derive `PartialEq`"),
            Needs::Order if !(self.is_int(t) || matches!(t, BOOL | CHAR | STRING | REF_STR)) => ("unsupported", "only integers, bool, char and text can be sorted"),
            Needs::Text if !self.tt.holds_text(t) => ("unsupported", "it is not text"),
            Needs::Default if !self.tt.is_default(&self.tt.vars, t) => ("not-default", "there is no default value of it"),
            Needs::Show | Needs::ShowError if !self.tt.finds(t, Known::Debug) => ("not-printable", "it does not derive `Debug`, and a failure prints it"),
            _ => return,
        };
        let part = if op == CLONE { self.blame(t, |tt, v, t| tt.is_clone(v, t)) } else { t };
        if part == ERR { return }
        let of = if m.on & builtin::HOLDER != 0 { "with values" } else { "on elements" };
        let msg = format!("`{}` cannot be used {of} of type `{}`, because {what}", m.name, self.show(part));
        self.report(lacks, at, msg, None);
    }

    fn looks_for_text(&self, t: Tv) -> bool { self.is_text(t) && t != STRING && t != STR && self.tt.kind(t) != Some(Kind::RefMut) }
    /// A char or text to look for.
    fn pattern(&mut self, a: u32) {
        self.c.needs_flow = true;
        let t = self.any(a, Exp::None);
        let t = self.res(t);
        if t == CHAR || t == ERR { return }
        let n = self.node(a);
        // As in `text.replace(v[0], "")` where a later line says what is in `v`.
        if self.is_open_var(t) { return self.waits.push((Wait::Pattern, (n.start, n.end), t)) }
        if t == NEVER || self.is_unknown(t) { return self.unknown_type(a) }
        if self.looks_for_text(t) { return }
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
        if name == b"clone" && t >= STRUCT && !self.tt.is_unsized(t) && self.tt.is_ref(whole) && !self.tt.finds(t, Known::Clone) {
            let m = format!("`{}` cannot be cloned, so this would only copy the reference; derive `Clone` for it", self.show(t));
            self.report("unsupported", at, m, None);
            return None;
        }
        if name == b"clone" && self.tt.as_struct(t).is_some() && self.tt.finds(t, Known::Clone) { return Some(CLONE) }
        let mut op = builtin::find(name, self.groups(t));
        // Unsigned numbers have no `abs`.
        if op == Some(builtin::INT_ABS) && is_unsigned(t) { op = None }
        match op {
            // These are also there for references, and then want one. Not to floats, which are not `Ord`.
            Some(op) if matches!(op, builtin::MIN | builtin::MAX) && self.tt.is_ref(whole) && !is_float_ty(t) => {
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
            if self.tt.field_named(s, name).is_some() {
                return self.report("unknown-method", at, format!("`{shown}` is a field of `{owner}`, not a method; leave out the `()`"), None);
            }
            if let Some(of) = self.only_for(t, name) {
                return self.report("unknown-method", at, format!("`{owner}` has no method `{shown}`; that is only there for `{of}`"), None);
            }
            if self.member(t, name).is_some() {
                let m = format!("`{shown}` does not take `self`; call it as `{owner}::{shown}(..)`");
                return self.report("unknown-method", at, m, None);
            }
            if name == b"clone" {
                return self.report("unknown-method", at, format!("`{owner}` has no method `clone`; add `#[derive(Clone)]` to it"), None);
            }
            if self.in_rust(t, &shown) {
                let m = match crate::rust_names::method_help(&owner, &shown) {
                    Some(help) => format!("method `{shown}` is not supported on `{owner}`; {help}"),
                    None => format!("method `{shown}` is not supported on `{owner}`"),
                };
                return self.report("unsupported", at, m, None);
            }
            let near = self.near_member(t, name, false);
            if near.is_none() && let Some(to) = self.tt.custom_target(t) { return self.no_method(self.base_of(to), name, at) }
            if near.is_none() && self.tt.custom_deref(t) {
                return self.report("unsupported", at, format!("looking up `{shown}` through the `Deref` implementation of `{owner}` is not supported; import `std::ops::Deref` or `DerefMut` and call `.deref().{shown}(..)` or `.deref_mut().{shown}(..)` instead"), None);
            }
            if near.as_ref() == Some(&shown) { return self.private(t, at) }
            return self.report("unknown-method", at, format!("`{owner}` has no method `{shown}`"), near.map(|s| use_instead(at, s)));
        }
        let groups = self.groups(t);
        let real = self.in_rust(t, &shown);
        if real && let Some(help) = crate::rust_names::method_help(&owner, &shown) {
            return self.report("unsupported", at, format!("method `{shown}` is not supported on `{owner}`; {help}"), None);
        }
        if t >= STRUCT {
            if !real && groups & (SLICE | builtin::HOLDER) != 0 && crate::rust_names::method("Iterator", &shown) {
                let m = format!("`{owner}` has no method `{shown}`, but iterators have; write `.iter().{shown}(..)`");
                return self.report("unknown-method", at, m, Some(insert(at.0, "iter().", "go over what is in it")));
            }
        }
        let known = |m: &&builtin::Method| m.on & groups != 0;
        let mut has: Vec<&str> = builtin::METHODS.iter().filter(known).map(|m| m.name).collect();
        for of in self.kind_names(t) { if of.std { has.extend(crate::instance::std_members(of.name)) } }
        let sign = self.is_int(t) && shown == "abs";
        // What Rust has is no misspelling of something else.
        let near = if real || sign { None } else if has.contains(&"len") && matches!(name, b"length" | b"size" | b"count") { Some("len".into()) } else { suggest(name, has.iter().map(|n| n.as_bytes())) };
        let list = if sign { "; its type has no sign".into() } else if has.is_empty() || has.len() > 40 { String::new() } else { format!("; there are {}", has.join(", ")) };
        let code = if real { "unsupported" } else { "unknown-method" };
        self.report(code, at, format!("method `{shown}` is not supported on `{owner}`{list}"), near.map(|s| use_instead(at, s)));
    }

    /// What a name may be a misspelling of.
    fn near_member(&self, t: Tv, name: &[u8], constant: bool) -> Option<String> {
        let s = self.tt.as_struct(t).filter(|s| s.closure.is_none())?;
        if crate::is_std(s.sym) { return suggest(name, crate::instance::std_members(self.sigs.name(s.sym)).map(str::as_bytes)) }
        suggest(name, self.sigs.members(self.sigs.name(s.sym), constant))
    }
    /// Has a type this method in Rust?
    fn in_rust(&mut self, t: Tv, name: &str) -> bool {
        let mut of = self.kind_names(t);
        crate::rust_names::of_all(name) || of.any(|n| (n.std || t < STRUCT) && crate::rust_names::method(n.name, name))
            || crate::rust_names::method("Iterator", name) && self.tt.is_iterator(t)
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
            if self.p.raw(n.start, n.end).last().is_some_and(u8::is_ascii_digit) { fix = hint(n.end, ty) }
        } else if n.kind == K::Path && n.c != NONE && !whole {
            let d = self.c.decls[n.c as usize];
            let declares = |l: &&Node| l.kind == K::Let && l.op == NO_TY && self.p.extra[l.a as usize] == d.start;
            if self.p.nodes.iter().any(|l| declares(&l)) { fix = hint(d.end, &format!(": {ty}")) }
        }
        let msg = format!("the number type must be known before calling `{}`", self.text(at));
        self.report(if float { "ambiguous-float" } else { "ambiguous-integer" }, at, msg, fix);
    }

    /// `catch_unwind(x)`, where what `x` is says which function that calls.
    #[cold]
    #[inline(never)]
    fn catches(&mut self, id: u32, arg: u32, sym: SymId, typed: [u32; 2], at: (u32, u32)) -> Tv {
        let got = self.expr(arg, Exp::None);
        let asserted = self.tt.as_struct(self.res(got)).is_some_and(|s|
            crate::is_std(s.sym) && self.sigs.name(s.sym) == "AssertUnwindSafe");
        let sym = if asserted { instance::std_item("catch_asserted").unwrap().0 } else { sym };
        let c = self.fresh(sym, self.sigs.function(sym).unwrap(), vec![], typed, at);
        let (params, ret) = self.signature(&c, at);
        self.coerce(arg, got, params[0]);
        self.c.calls.push(call::Called { node: id, key: self.key_of(id), sym, env: c.env, stars: 0, borrow: None });
        ret
    }
    /// Calls of an `unsafe fn` belong into an `unsafe` block.
    #[cold]
    #[inline(never)]
    pub(super) fn careful(&mut self, id: u32, n: Node, f: &FnSig, at: (u32, u32)) {
        if !f.danger || self.tt.frame.std { return }
        if self.exact.1 == id && id != 0 {
            return self.report("unsupported", at, "an `unsafe fn` as a value is not supported; write a closure with an `unsafe` block".into(), None);
        }
        if self.p.unsafe_blocks.iter().any(|&(a, b)| a <= n.start && n.end <= b) { return }
        self.report("unsafe-operation", at, format!("`{}` is an `unsafe fn`, so calling it requires an unsafe block", self.text(at)), None);
    }
    fn user_method(&mut self, id: u32, n: Node, t: Tv, (sym, f): (SymId, &'s FnSig)) -> Tv {
        if f.danger { self.careful(id, n, f, (n.start, n.end)) }
        let op = match f.params[0] { crate::Type::Ref(..) => BY_REF, crate::Type::RefMut(..) => BY_MUT, _ => BY_VALUE };
        if op != BY_VALUE {
            if self.tt.kept_by(f) & 1 != 0 { self.fix_address(n.a) } else { self.needs_address(n.a) }
            self.c.needs_flow = true;
            if op == BY_MUT { self.will_change(n.a) }
        } else {
            // The receiver is passed as a value. A computed reference must
            // be dereferenced before lowering writes the argument's fields.
            if self.is_reference(self.res(self.c.tys[n.a as usize])) { self.star(n.a) }
            self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t);
        }
        self.p.nodes[id as usize].op = op;
        self.p.extra[n.b as usize - 1] = sym.0;
        self.callee(sym);
        if crate::lower::guarded_std_int(self.sigs, sym).is_some() { self.heavy = true; }
        self.arguments(n, f, 1, self.name_before(n.b))
    }

    fn callee(&mut self, sym: SymId) { self.c.callees.add(sym); }

    /// What the compiler does for the traits that it knows, as bodies in `instance::built` say it.
    fn special(&mut self, id: u32, n: Node, name: &[u8]) -> Option<Tv> {
        if let Some(name) = name.strip_prefix(b"atomic_") {
            let i = special::ATOMICS.iter().position(|a| a.0 == name)?;
            let op = special::ATOMICS[i].1;
            let t = if op.inputs() == 0 { UNIT } else { self.written(BIG_TY, self.p.extra[(n.b + n.c) as usize])? };
            for j in 0..n.c {
                let want = if j as usize >= op.inputs() { U8 } else if j == 0 { USIZE } else { t };
                self.argument(self.p.extra[(n.b + j) as usize], want);
            }
            self.p.nodes[id as usize] = Node { kind: K::Raw, op: special::ATOMIC + i as u8, a: t, ..n };
            (self.heavy, self.c.keeps) = (true, true);
            return Some(if op.ret(crate::types::machine(t)) == pon_ir::Ty::Unit { UNIT } else { t });
        }
        let op = match name {
            b"order" => special::ORDER, b"total" => special::TOTAL, b"default_of" => special::DEFAULT, b"cloned" => special::CLONED,
            b"array_length" => special::ARRAY_LENGTH, b"kind_of" => special::KIND_OF, b"type_key" => special::TYPE_KEY, b"exact_size" => special::SIZE_OF, b"exact_align" => special::ALIGN_OF, b"room_of" => special::ROOM_OF, b"sure_room" => special::SURE_ROOM, b"type_name_at" => special::TYPE_NAME, b"type_name_len" => special::TYPE_NAME_LEN, b"loud" => special::LOUD, b"unwinds" => special::UNWINDS, b"careful" => special::CAREFUL, b"in_place" => special::IN_PLACE, b"on_panic" => special::ON_PANIC, b"step" => special::STEP, b"align" => special::ALIGN, b"address" => special::ADDRESS, b"extent" => special::EXTENT, b"refer" => special::REFER, b"read" => special::READ, b"peek" => special::PEEK, b"write" => special::WRITE, b"blank" => special::BLANK, b"zeroed" => special::ZEROED, b"there" => special::THERE, b"copy" => special::COPY, b"ordering" => special::ORDERING, b"shown" => special::SHOWN, b"shown_debug" => special::SHOWN_DEBUG, b"hashed" => special::HASHED, b"dropped" => special::DROPPED, b"emptied" => special::EMPTIED,
            b"resume_record" => special::RESUME, b"forget_val" => special::FORGET, b"discrim_of" => special::DISCRIM,
            _ => return None,
        };
        let mut of = self.ret;
        for i in 0..n.c { let t = self.any(self.p.extra[(n.b + i) as usize], Exp::None); if i == 0 { of = self.behind(t) } }
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op) = (K::Raw, op);
        (self.heavy, self.c.keeps) = (true, true);
        Some(match op {
            special::ORDER => I32,
            special::DISCRIM => Prim::I64 as Tv,
            special::TOTAL | special::SHOWN | special::SHOWN_DEBUG => self.ret,
            special::ORDERING => self.tt.named("Ordering").unwrap_or(ERR),
            special::ARRAY_LENGTH | special::KIND_OF | special::SURE_ROOM..=special::TYPE_NAME_LEN | special::LOUD..=special::IN_PLACE | special::STEP | special::ALIGN | special::BLANK | special::ZEROED | special::THERE | special::COPY | special::DROPPED => {
                let at = (n.b + n.c) as usize;
                let of = if n.op == TYPED { self.written_as(BIG_TY, self.p.extra[at], None, matches!(op, special::KIND_OF | special::SURE_ROOM..=special::TYPE_NAME_LEN)) } else { None };
                // Lowering finds the type there.
                self.p.nodes[id as usize].a = self.c.tys.len() as u32;
                self.p.nodes.push(Node { kind: K::Err, ..n });
                self.c.tys.push(of.unwrap_or(if op == special::UNWINDS { UNIT } else { ERR }));
                match op { special::ARRAY_LENGTH | special::KIND_OF | special::SURE_ROOM..=special::TYPE_NAME_LEN | special::STEP | special::ALIGN => USIZE, special::LOUD..=special::IN_PLACE => BOOL, special::COPY | special::DROPPED => UNIT, _ => of.unwrap_or(ERR) }
            }
            special::ADDRESS | special::EXTENT => USIZE,
            special::REFER | special::READ | special::PEEK => { self.made.push(id); self.new_var(ANY) }
            special::WRITE | special::HASHED | special::EMPTIED | special::ON_PANIC | special::FORGET => UNIT,
            special::RESUME => NEVER,
            _ => of,
        })
    }

    /// `Vec::new()`, `String::from(..)`, `std::process::exit(..)` and, for the
    /// library, operations on memory. None if it is none of these.
    fn special_call(&mut self, id: u32, n: Node, [qs, qe, s, e, _]: [u32; NAME]) -> Option<Tv> {
        // In `Vec::<i32>::new()` the type is written.
        let written = if qe == IN_TYPES { Some(&self.p.types[qs as usize].0) } else { None };
        let (q, name) = self.real([qs, qe, s, e, 0]);
        let (q, name) = (match written { None => &*q, Some(crate::Type::Vec(_)) => b"Vec", Some(crate::Type::String) => b"String", _ => b"" }, &*name);
        // `Rows::new()` for `type Rows = Vec<String>`.
        let other = if (written.is_none() || q.is_empty()) && qe != 0 && matches!(name, b"new" | b"with_capacity" | b"from") { self.list_named([qs, qe, s, e, 0], q) } else { None };
        let q: &[u8] = match other { Some(STRING) => b"String", Some(_) => b"Vec", None if qe == IN_TYPES && q.is_empty() => return None, None => q };
        // `from` is one of a trait.
        if name == b"from" && !self.tt.frame.std && matches!(q, b"Vec" | b"String") && self.sigs.has_impls() && self.sigs.own_traits_with("from", self.tt.tests) {
            let t = if q == b"String" { STRING } else if let Some(t) = other { t } else if qe == IN_TYPES { self.qualified([qs, qe, s, e, 0])? } else { let elem = self.new_var(ANY); self.tt.def(Kind::Vec, elem, 0) };
            if self.program_has(t, name, (s, e)) {
                for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
                return Some(ERR);
            }
        }
        let first = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        if self.tt.frame.std && q == b"lib" {
            let (sym, f) = library::named(name)?;
            for i in 0..n.c {
                let (a, want) = (self.p.extra[(n.b + i) as usize], self.declared(&f.params[i as usize]));
                let t = self.expr(a, Exp::Has(want));
                self.coerce(a, t, want);
            }
            (self.p.nodes[id as usize].a, self.heavy) = (sym.0, true);
            self.callee(sym);
            return Some(self.declared(&f.ret));
        }
        if q.is_empty() {
            if !self.tt.sigs.is_library() && !self.tt.frame.std { return None }
            if self.tt.frame.std && let Some(t) = self.special(id, n, name) { return Some(t) }
            let op = library::RAW.iter().position(|r| r.name.as_bytes() == name)?;
            for i in 0..n.c {
                let a = self.p.extra[(n.b + i) as usize];
                let want = library::RAW[op].args[i as usize];
                let t = self.expr(a, Exp::Has(want));
                self.coerce(a, t, want);
            }
            let node = &mut self.p.nodes[id as usize];
            // Raw indices can exceed 199. Higher opcodes are reserved for
            // special operations and atomics, so keep the index in a.
            (node.kind, node.op, node.a) = (K::Raw, 0, op as u32);
            return Some(library::RAW[op].ret);
        }
        if name == b"from" && n.c == 1 && !self.is_const && matches!(q, b"Vec" | b"String") {
            // The usual ones are made in place, and all others are calls of the trait `From`.
            let t = self.any(first, Exp::None);
            let t = self.res(t);
            self.set_aside(first);
            let usual = t == ERR || if q == b"Vec" { self.tt.kind(t) == Some(Kind::Array) } else { t < STRUCT && t != STRING && !self.is_unknown(t) || self.is_reference(t) };
            if !usual { return None }
        }
        let (op, args) = match (q, name) {
            (b"Vec" | b"String", b"new") => (make::NEW, 0),
            (b"Vec" | b"String", b"with_capacity") => (make::CAPACITY, 1),
            (b"Vec", b"from") => (make::ARRAY, 1),
            (b"String", b"from") => (make::TEXT, 1),
            (b"char", _) if let Some(t) = self.char_function(id, n, name, (s, e)) => return Some(t),
            (b"std::process", b"exit") => (0, 1),
            (b"std::process", b"abort") => (0, 0),
            // The library has more of them.
            (b"Vec" | b"String", b"clone_from" | b"default" | b"from_str" | b"try_from" | b"from_iter" | b"into_iter" | b"extend" | b"eq" | b"ne" | b"cmp" | b"partial_cmp" | b"as_ref" | b"deref") => return None,
            (b"Vec" | b"String", _) if crate::instance::std_item(&format!("{}::{}", String::from_utf8_lossy(q), String::from_utf8_lossy(name))).is_some() => return None,
            (b"Vec" | b"String", _) if self.traits_with(name, false, s).iter().any(|t| !crate::is_std(t.0)) => return None,
            (b"Vec" | b"String", _) => {
                let known = crate::rust_names::method(&String::from_utf8_lossy(q), &String::from_utf8_lossy(name));
                let near = if known { None } else { suggest(name, [&b"new"[..], b"with_capacity", b"from"].into_iter()) };
                let m = match (q, name) {
                    _ => format!("`{}::{}` is not supported; there are `new`, `with_capacity` and `from`", String::from_utf8_lossy(q), self.text((s, e))),
                };
                self.report("unsupported", (s, e), m, near.map(|n| use_instead((s, e), n)));
                for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
                return Some(ERR);
            }
            _ => return None,
        };
        if self.is_const && op != make::NEW {
            self.report("unsupported", (n.start, n.end), "a constant has no memory of its own, so a `Vec` or `String` in it is empty, as `Vec::new()` gives it; use `&[T]` or `&str`, or build it in a function".into(), None);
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
            if first != NONE {
                let t = self.expr(first, Exp::Has(I32));
                self.coerce(first, t, I32);
            }
            NEVER
        } else if op == make::TEXT {
            self.c.needs_flow = true;
            let t = self.any(first, Exp::None);
            let t = self.res(t);
            if self.is_unknown(t) {
                self.report("unsupported", (s, e), "what `String::from` is given here is not known yet; write a closure that says it, as in `|s: &str| String::from(s)`".into(), None);
                return Some(ERR);
            }
            if t != ERR && t != CHAR && t != REF_STR && !self.tt.get(t).is_some_and(|d| d.kind == Kind::Ref && self.res(d.elem) == STRING) {
                let m = format!("expected a `&str` or `char` to make a `String` from, found `{}`", self.show(t));
                self.report("type-mismatch", self.span(first), m, (t == STR).then(|| insert(self.node(first).start, "&", "borrow it")));
            }
            STRING
        } else if op == make::ARRAY {
            let t = self.expr(first, Exp::None);
            match self.tt.get(self.res(t)) {
                Some(Def { kind: Kind::Array, elem, .. }) => { self.needs_address(first); self.tt.def(Kind::Vec, elem, 0) }
                _ => ERR,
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
        if qe == IN_TYPES && q == b"Vec" && other.is_none() && let Some(t) = self.qualified([qs, qe, s, e, 0]) && !self.unify(result, t) { self.mismatch(id, result, t, false) }
        if let Some(t) = other {
            if !self.unify(result, t) { self.mismatch(id, result, t, false) }
            if let Some(i) = self.named_type([qs, qe, s, e, 0], false, t) { self.say(id, vec![(says::WHOLE, i)]) }
        }
        if qe == IN_TYPES && other.is_none() && self.says(qs) { self.say(id, vec![(says::WHOLE, qs)]) }
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op, node.a) = (kind, op, first);
        Some(result)
    }

    /// The `Vec` or `String` that the part before `::` is an alias of.
    fn list_named(&mut self, name: [u32; NAME], q: &[u8]) -> Option<Tv> {
        let of = if name[1] == IN_TYPES { crate::modules::name_in(&self.p.types[name[0] as usize].0)? } else { std::str::from_utf8(q).ok()? };
        if !matches!(self.tt.look(of), Some((_, Sig::Alias(_)))) { return None }
        let before = self.p.diags.len();
        let t = self.qualified(name);
        // Who asks next says what is wrong.
        self.p.diags.truncate(before);
        let t = self.res(t?);
        (t == STRING || self.tt.kind(t) == Some(Kind::Vec)).then_some(t)
    }

    fn call(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let name = self.name_before(n.b);
        if n.op == KNOWN { return self.known_call(id, n, name, exp) }
        if let Some(t) = self.variant_call(id, n, name, exp) { return t }
        let known = self.static_method(name);
        if n.op == TYPED && !self.tt.frame.std && !self.sigs.is_library() && (known.is_some_and(|k| k.1 != builtin::PARSE) || name[1] == 0 && self.find(name[2], name[3], name[4]).is_some()) { self.no_types(name) }
        if let Some((t, op)) = known {
            if self.has_two(t, name) { return ERR }
            return self.static_call(id, n, name, t, op);
        }
        if (name[1] != 0 || self.sigs.is_library() || self.tt.frame.std || self.sigs.has_uses() || !self.p.uses.is_empty()) && let Some(t) = self.special_call(id, n, name) {
            if n.op == TYPED && !self.tt.frame.std && !self.sigs.is_library() { self.no_types(name) }
            return t;
        }
        // A variable that can be called, or a constant?
        let is_local = name[1] == 0 && self.find(name[2], name[3], name[4]).is_some();
        if is_local || self.p.src(name[2], name[3])[0].is_ascii_uppercase() && self.names_constant(name) {
            if n.op == TYPED && !is_local { self.no_types(name) }
            return self.called_value(id, n, name);
        }
        let typed = if n.op == TYPED { let at = (n.b + n.c) as usize; [self.p.extra[at], self.p.extra[at + 1]] } else { [0; 2] };
        let before = self.tt.wants.len();
        let callee = match self.planned(id) {
            Some(p) => {
                let env = p.env.iter().map(|t| self.tt.known(t)).collect();
                self.sigs.function(p.sym).map(|f| call::Callee { sym: p.sym, f, env, says: vec![] })
            }
            None => { self.in_constant = false; self.named_callee(name, typed) }
        };
        if callee.as_ref().map_or(self.in_constant, |c| c.f.is_constant()) {
            if n.op == TYPED { self.no_types(name) }
            self.tt.wants.truncate(before);
            return self.called_value(id, n, name);
        }
        let Some(callee) = callee else {
            for i in 0..n.c {
                self.any(self.p.extra[(n.b + i) as usize], Exp::None);
            }
            return ERR;
        };
        // A wrapper can come from a variable, projection or another function.
        // Resolve it by type before selecting FnOnce. Check its expression once.
        if crate::is_std(callee.sym) && self.sigs.name(callee.sym) == "catch_unwind"
            && self.planned(id).is_none() && n.c == 1 && typed[1] == 0
            && let arg = self.p.extra[n.b as usize] && self.node(arg).kind != K::Closure
        {
            self.tt.wants.truncate(before);
            return self.catches(id, arg, callee.sym, typed, (name[2], name[3]))
        }
        if callee.f.danger { self.careful(id, n, callee.f, (name[2], name[3])) }
        let callee = if callee.f.hides() { self.direct(callee) } else { callee };
        if callee.f.body.is_some() || crate::is_std(callee.sym) { return self.pass(id, n, &callee, 0, name, exp) }
        let (sym, f) = (callee.sym, callee.f);
        if self.c.callees.add(sym) {
            if !matches!(f.ret, crate::Type::Prim(crate::Prim::Unit | crate::Prim::Never)) && self.sigs.starts(sym) {
                let m = format!("`{}` cannot be called, because it tells about an error itself; put what it does in another function", self.text((name[2], name[3])));
                self.report("unsupported", (name[2], name[3]), m, None);
            }
        }
        self.p.nodes[id as usize].a = sym.0;
        self.say(id, callee.says);
        self.arguments(n, f, 0, name)
    }

    #[cold]
    fn names_constant(&mut self, name: [u32; NAME]) -> bool {
        if name[1] != IN_TYPES && let Some(found) = self.global(name) { return matches!(found.1, Sig::Const(_)) }
        if name[1] == 0 { return false }
        let before = self.p.diags.len();
        let t = self.qualified(name);
        self.p.diags.truncate(before);
        let Some(t) = t.map(|t| self.res(t)).filter(|t| *t != ERR && *t != REF_STR) else { return false };
        self.own_function(t, self.p.src(name[2], name[3])).is_some_and(|f| matches!(self.sigs.signature(f.0), Some(Sig::Const(_))))
    }
    /// A call of what a variable or constant has.
    fn called_value(&mut self, id: u32, n: Node, name: [u32; NAME]) -> Tv {
        let value = Node { end: name[3], a: name[2], b: name[3], c: name[4], kind: K::Path, op: 0, flags: 0, depth: 0, ..n };
        let value = if name[1] == 0 { value } else { Node { kind: K::Long, a: n.b - NAME as u32, b: 0, c: 0, ..value } };
        self.p.nodes.push(value);
        self.c.tys.push(ERR);
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.a) = (K::Invoke, self.c.tys.len() as u32 - 1);
        self.invoke(id, Node { a: self.c.tys.len() as u32 - 1, ..n })
    }

    /// Such a name is used as a function, value or pattern.
    #[cold]
    pub(super) fn only_a_type(&mut self, code: &'static str, at: (u32, u32)) {
        self.report(code, at, format!("`{}` is a type here, and cannot be used like that; write the name of a struct or variant itself, or its whole path", self.text(at)), None);
    }

    /// The function a call names; None after reporting that there is none.
    #[inline]
    fn called(&mut self, path @ [_, qe, s, e, hash]: [u32; NAME]) -> Option<(SymId, &'s FnSig)> {
        let (at, name) = ((s, e), self.p.src(s, e));
        // What became of `format_args!`: no name that someone wrote has a mark.
        if qe == 0 && name.starts_with(b"__formed") && s > 0 && crate::marks::is_mark(self.p.raw(s - 1, s)[0]) {
            return match std::str::from_utf8(name).ok().and_then(instance::std_item) { Some((sym, Sig::Fn(f))) => Some((sym, f)), _ => None };
        }
        if qe == 0 && self.find(s, e, hash).is_some() {
            self.report("not-a-function", at, format!("`{}` is a variable, not a function", self.text(at)), None);
            return None;
        }
        let found = if self.tt.frame.std { std::str::from_utf8(name).ok().and_then(|n| self.sigs.look(n, true)) } else { self.global(path) }.or_else(|| std::str::from_utf8(name).ok().filter(|n| crate::names::is_prelude(n)).and_then(|n| self.sigs.look(n, false)));
        match found {
            Some((sym, Sig::Fn(f))) => Some((sym, f)),
            Some((_, Sig::Alias(_))) => { self.only_a_type("not-a-function", at); None }
            Some((_, Sig::Struct(s))) if s.variants.is_none() && s.form == crate::Form::Tuple && !name[0].is_ascii_uppercase() => { self.small_letter(at); None }
            Some((_, Sig::Const(_))) => { self.in_constant = true; None }
            Some(_) => { self.report("not-a-function", at, format!("`{}` is not a function", self.text(at)), None); None }
            None => { self.no_function(path); None }
        }
    }
    #[cold]
    #[inline(never)]
    fn no_function(&mut self, path @ [_, _, s, e, _]: [u32; NAME]) {
        let (at, name) = ((s, e), self.p.src(s, e));
        if let Some(p) = self.inside(name, true) {
            let m = format!("there is no function `{0}` outside `impl`; write `{p}{0}(..)`", self.text(at));
            self.report("unknown-function", at, m, Some(insert(at.0, p, "say where it is")));
            return;
        }
        if let Some(m) = crate::rust_names::lacking(&self.here(&self.text(at), at.0, Space::Value)) { self.report("unsupported", at, m.into(), None); return }
        if let Some(path) = crate::names::item_of(&self.text(at)) {
            let m = format!("there is no function `{}` in this file; for that of the library write `{path}`", self.text(at));
            self.report("unknown-function", at, m, Some(use_instead(at, path)));
            return;
        }
        let near = suggest(name, self.sigs.names(|s| matches!(s, Sig::Fn(_)))).filter(|n| self.tt.is_near(n));
        let near = near.or_else(|| [&b"println"[..], b"print", b"eprintln", b"eprint", b"format", b"panic", b"assert", b"assert_eq", b"assert_ne"]
            .contains(&name).then(|| format!("{}!", self.text(at))));
        self.report("unknown-function", at, format!("there is no function `{}`", self.unknown(path)), near.map(|s| use_instead(at, s)));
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
        let kept = self.tt.kept_by(f);
        for i in 0..n.c as usize {
            let a = self.p.extra[n.b as usize + i];
            let want = if right_count { self.declared(&params[i]) } else { ERR };
            if want >= DEF || self.p.nodes[a as usize].kind == K::Ref || want == ERR {
                self.argument(a, want);
                if want == ERR { continue }
                if params[i].has_static() { self.keep(a, want) }
                // The result may lead to the variable.
                let m = self.node(a);
                if kept >> (i + skip) & 1 != 0 && m.kind == K::Ref && !self.tt.is_unsized(self.behind(want)) { self.fix_address(m.a) }
            } else {
                let t = self.expr(a, Exp::Has(want));
                self.coerce(a, t, want);
            }
        }
        let ret = self.declared(&f.ret);
        // One without parameters can give a reference too, that lasts for ever.
        if kept != 0 || ret >= STRUCT && ret != REF_STR && self.tt.holds(&self.tt.vars, ret) { (self.c.keeps, self.c.needs_flow) = (true, true) }
        ret
    }

    /// A type in the signature of another function.
    #[inline]
    fn declared(&mut self, t: &'s crate::Type) -> Tv {
        if let crate::Type::Prim(p) = t { return *p as Tv }
        self.tt.resolve(t, "", At::Fn).unwrap_or_else(|e| {
            self.tt.blocked = true;
            if let Trouble::Cycle(at) = e && !self.tt.is_alias(at) { self.tt.cycle = Some(at) }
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
    fn refer(&mut self, a: u32, mut t: Tv, want: Tv, call: bool) -> bool {
        let Some((target, to)) = self.pointee(want) else { return false };
        let first = t;
        if self.is_exact(a) && !self.unify(t, want) { self.mismatch(a, t, want, false); return false }
        let original = t;
        // For a `dyn`, rustc takes nothing away: it is a reference to it, or to something that has its trait.
        let at = self.span(a);
        if self.is_template && is_param(to) && self.behind(t) != to { self.c.behind.push(at) }
        let object = self.tt.is_object(to) && !self.plan.is_some_and(|p| p.behind.contains(&at));
        if !object { t = self.fewer(a, t, want, (target, to)) }
        let a = self.tail(a);
        // A reference to a smart pointer can turn into a reference to its target.
        while !object && !self.is_unknown(to) && let Some((kind, b)) = self.pointee(t)
            && (target == Kind::Ref || kind == Kind::RefMut) && let Some(inner) = self.led_to(b) {
            if self.unify(b, to) { break }
            self.star(a);
            self.star(a);
            t = self.tt.def(target, inner, 0);
            self.wrap(a, K::Ref, t);
            if target == Kind::RefMut { self.p.nodes[a as usize].op = PASS_MUT; self.will_change(self.node(a).a) }
            if self.is_reference(inner) { t = self.fewer(a, t, want, (target, to)) }
        }
        // An array behind more than one reference or in a box does not turn into a slice as well.
        if t != first && self.tt.kind(to) == Some(Kind::Slice) && self.tt.kind(self.behind(t)) == Some(Kind::Array) { self.mismatch(a, first, want, false); return false }
        // What is not known yet becomes this very type.
        let mut t = if self.is_unknown(t) && self.unify(t, want) { self.res(t) } else { t };
        // A `&mut` that is part of something is not moved out of it, but borrowed again.
        if self.tt.kind(t) == Some(Kind::RefMut) && let K::Field | K::Index | K::Deref = self.node(a).kind {
            let to = self.behind(t);
            self.star(a);
            t = self.tt.def(target, to, 0);
            self.wrap(a, K::Ref, t);
            if target == Kind::RefMut { self.p.nodes[a as usize].op = PASS_MUT; self.will_change(self.node(a).a) }
        }
        let n = self.node(a);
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
        if object && have != to {
            let want = self.tt.def(target, to, 0);
            return self.become_object(a, want, have, to);
        }
        // Use the library Deref / DerefMut implementation to produce the byte slice and
        // its length. The owner itself is a single-word reference.
        if (target == Kind::Ref || kind == Kind::RefMut) && have != to && let (Some(h), Some(w)) = (self.tt.as_struct(have), self.tt.as_struct(to))
            && instance::is_std(h.sym) && instance::is_std(w.sym)
            && matches!((self.sigs.name(h.sym), self.sigs.name(w.sym)), ("PathBuf", "Path") | ("OsString", "OsStr")) {
            if n.kind == K::Ref { self.fix_address(n.a); }
            self.star(a);
            self.wrap(a, K::Deref, to);
            self.shared_deref(a, self.node(a).a, have, to);
            self.wrap(a, K::Ref, want);
            if target == Kind::RefMut { self.p.nodes[a as usize].op = PASS_MUT; self.will_change(self.node(a).a); }
            return true;
        }
        // Array unsizing applies directly to a reference. Deref coercion
        // may reach a slice (e.g. through Vec), but cannot also unsize.
        if t != original && self.tt.kind(have) == Some(Kind::Array) && self.tt.kind(to) == Some(Kind::Slice)
            && self.behind(original) != have {
            self.mismatch(a, original, want, false);
            return false;
        }
        // `&RefCell<S>` as `&RefCell<dyn Trait>`.
        if t == original && to >= STRUCT && have != to && let Some((x, o)) = self.cells(have, to) {
            let want = self.tt.def(target, to, 0);
            return self.become_object(a, want, x, o);
        }
        if self.fits(have, to) {
            let slice = self.tt.kind(to) == Some(Kind::Slice) && self.tt.kind(have) != Some(Kind::Slice);
            if slice && matches!(n.kind, K::Path | K::Ref) { self.p.nodes[a as usize].op |= PASS_SLICE }
            if self.c.turned == NONE && matches!(self.tt.kind(have), Some(Kind::Vec | Kind::String)) && !self.tt.same(have, to) { self.c.turned = a }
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

    /// What is known of an expression that turns into something of type `o`: of a closure, how it is called.
    fn about(&self, id: u32, o: Tv) -> Exp { match self.node(id).kind { K::Closure | K::Path => Exp::Has(o), K::Block | K::If | K::Match => Exp::Like(o), _ => Exp::None } }
    /// A reference to an `x`, or one in a `Box`, turns into one to the `dyn` `o`, which makes `want` of the whole.
    fn become_object(&mut self, id: u32, want: Tv, x: Tv, o: Tv) -> bool {
        let at = self.span(id);
        if self.tt.is_object(x) {
            if self.unify(x, o) { return true }
            let from = self.tt.as_struct(x).unwrap();
            let to = self.tt.as_struct(o).unwrap();
            let target = self.tt.auto_trait(to.sym);
            let available = self.tt.asked_for(from.sym).into_iter().fold(from.markers, |bits, sym| bits | self.tt.auto_trait(sym));
            if (target != 0 || from.sym == to.sym && from.args.len() == to.args.len()
                && from.args.iter().zip(&to.args).all(|(&a, &b)| self.tt.same(a, b)))
                && (target | to.markers) & !available == 0 {
                self.c.tys[id as usize] = want;
                return true
            }
            let is_super = self.tt.object_traits(x).iter().skip(1).any(|tr| {
                let to = self.tt.as_struct(o).unwrap();
                tr.of == to.sym && tr.args.len() == 1 + to.args.len()
                    && tr.args[1..].iter().zip(&to.args).all(|(&a, &b)| self.tt.same(a, b))
            });
            let to = self.tt.as_struct(o).unwrap();
            if is_super && to.markers & !available == 0 {
                self.wrap(id, K::Object, want);
                (self.c.needs_flow, self.c.keeps, self.heavy) = (true, true, true);
                return true;
            }
            if self.show(x) == self.show(o) {
                let m = format!("this `{}` is for other lifetimes than the one that is needed here; write a closure that calls it, as in `Box::new(move |x| f(x))`", self.show(x));
                self.report("unsupported", at, m, None);
                return false;
            }
            let m = format!("a `{}` does not turn into a `{}` here; write a function that takes the one it is", self.show(x), self.show(o));
            self.report("type-mismatch", at, m, None);
            return false;
        }
        let Some(is) = self.tt.object_traits(o).into_iter().next() else { return false };
        let markers = self.tt.as_struct(o).unwrap().markers;
        for (bit, name) in [(crate::types::SEND, "Send"), (crate::types::SYNC, "Sync")] {
            if markers & bit != 0 {
                let of = instance::std_item(name).unwrap().0;
                self.tt.wants.push(Want { is: Trait { of, args: vec![x] }, assoc: vec![], at, by: None, open: None });
            }
        }
        // It must last until the reference is gone, and have an address.
        if let Node { kind: K::Ref, a, .. } = self.node(id) { if self.is_reference(x) { self.keep_place(a) } else { self.fix_address(a) } }
        let assoc = self.tt.object_names(&is).into_iter().filter_map(|n| self.tt.object_assoc(&is, &n).map(|t| (n, t))).collect();
        self.tt.wants.push(Want { is: Trait { of: instance::sized_sym(), args: vec![x] }, assoc: vec![], at, by: None, open: None });
        let w = Want { is: Trait { of: is.of, args: std::iter::once(x).chain(is.args[1..].iter().copied()).collect() }, assoc, at, by: None, open: None };
        // `&1 as &dyn T` cannot infer u8 from the only impl of T. A later
        // use of the same variable can still determine its numeric type.
        if self.casting && self.tt.any(&self.tt.vars, x, &|t| is_var(t) && matches!(self.tt.vars.state(t), INT | FLOAT)) {
            self.cast_wants.push(w)
        } else { self.tt.wants.push(w) }
        self.tt.changes.set(self.tt.changes.get() + 1);
        self.wrap(id, K::Object, want);
        (self.c.needs_flow, self.c.keeps, self.heavy) = (true, true, true);
        self.select();
        true
    }

    /// How many references does it consist of? None if that is not known yet.
    fn depth(&self, mut t: Tv) -> Option<(u32, Tv)> {
        let mut n = 0;
        while let Some((_, to)) = self.pointee(t) { (t, n) = (to, n + 1) }
        (!self.is_unknown(t)).then_some((n, t))
    }
    /// Take away the references that a `want` has not.
    fn fewer(&mut self, id: u32, t: Tv, want: Tv, (target, to): (Kind, Tv)) -> Tv {
        if self.is_unknown(to) { return t }
        if !self.is_reference(to) { return self.shorter(id, t, target) }
        let (Some((want, last)), Some((have, inner))) = (self.depth(want), self.depth(t)) else { return t };
        // All of them, if what they lead to has to lead on.
        let want = if self.led_to(inner).is_some() && !self.tt.fits_type(inner, last) { 1 } else { want };
        let (mut to, mut all) = (t, self.tt.kind(t) == Some(Kind::RefMut));
        for _ in want..have { to = self.behind(to); all &= self.tt.kind(to) == Some(Kind::RefMut) }
        // A `&mut` that is behind a `&` cannot change anything.
        if have <= want || target == Kind::RefMut && !all { return t }
        for _ in want..have { self.star(id) }
        if self.tt.kind(to) == Some(Kind::RefMut) { self.again(id, to, target) } else { to }
    }
    /// What is behind a `&mut` can only be borrowed again: this reference of the type `t`, as a `target`.
    fn again(&mut self, id: u32, t: Tv, target: Kind) -> Tv {
        let to = self.behind(t);
        self.star(id);
        let t = self.tt.def(target, to, 0);
        self.wrap(id, K::Ref, t);
        if target == Kind::RefMut { self.p.nodes[id as usize].op = PASS_MUT }
        t
    }
    /// A reference to references turns into one to what the last of them leads to.
    fn shorter(&mut self, id: u32, mut t: Tv, target: Kind) -> Tv {
        let (mut all, mut to) = (t, self.behind(t));
        while self.is_reference(to) {
            // A `&mut` that is behind a `&` cannot change anything.
            if self.tt.kind(all) != Some(Kind::RefMut) && target == Kind::RefMut { return t }
            all = to;
            to = self.pointee(to).map_or(ERR, |p| p.1);
        }
        while let Some((_, next)) = self.pointee(t) && self.is_reference(next) { self.star(id); t = next }
        if all != self.res(self.c.tys[id as usize]) || self.tt.kind(t) != Some(Kind::RefMut) || self.node(id).kind != K::Deref { return t }
        self.again(id, t, target)
    }

    /// Does a reference to a `t` turn into one to a `to`?
    fn fits(&mut self, t: Tv, to: Tv) -> bool {
        if to == STR { return matches!(t, STR | STRING | REF_STR) || self.is_open_var(t) && self.unify(t, STR) }
        if let (Some(want), Some(have)) = (self.tt.get(to), self.tt.get(t)) && want.kind == Kind::Slice && matches!(have.kind, Kind::Array | Kind::Vec) {
            return self.unify(have.elem, want.elem);
        }
        self.unify(t, to)
    }

    // -------------------------------------------- Assignment

    fn assign(&mut self, id: u32, n: Node) -> Tv {
        let ty = self.any(n.a, Exp::None);
        let mut ty = self.res(ty);
        let target = self.node(n.a);
        if matches!(target.kind, K::Const | K::Number | K::Str) {
            self.report("invalid-assignment", (target.start, target.end), "a constant cannot be assigned to".into(), None);
            ty = ERR;
        } else if self.tt.is_unsized(ty) {
            ty = self.unsized_value(n.a, ty, Exp::None);
        }
        self.will_change(n.a);
        if n.kind == K::Assign {
            let t = self.expr(n.b, if ty == ERR { Exp::None } else { Exp::Has(ty) });
            if self.tt.is_ref(ty) && self.forgot_star(target, ty, t) {
                self.c.tys[n.a as usize] = ERR;
                return UNIT;
            }
            self.coerce(n.b, t, ty);
            self.heavy |= ty >= STRUCT && !self.tt.is_copy(&self.tt.vars, ty);
        } else {
            let t = self.any(n.b, Exp::None);
            let r = self.res(t);
            if self.may_follow(ty) && r != ERR && r != NEVER || self.is_open_var(r) && ty != ERR && ty != NEVER || self.number_waits(n.op, true, ty, r) {
                self.put_off(id);
                self.c.needs_flow = true;
                return UNIT;
            }
            if let Some(t) = self.compound(id, n, ty, t) { return t }
        }
        match self.base(n.a) {
            Some(d) => {
                // A variable that is `mut` and has a value can always be assigned.
                let d = &self.c.decls[d as usize];
                self.c.needs_flow |= !d.mutable || d.ty >= DEF;
            }
            None if self.is_behind(n.a) => self.c.needs_flow = true,
            None if ty != ERR => {
                self.report("unsupported", (target.start, target.end), "assigning to a part of a temporary value is not supported; bind it with `let mut` first".into(), None);
            }
            None => {}
        }
        UNIT
    }
    /// `l op= r` for these types. Some if there is no more to say of it.
    fn compound(&mut self, id: u32, n: Node, ty: Tv, t: Tv) -> Option<Tv> {
            let mut r = self.res(t);
            if self.plan.is_some() && self.may_follow(r) { r = self.operands_planned(id, ty, r).1 }
            if (ty >= STRUCT || r >= STRUCT) && ty != STRING && self.overloaded(id, n.op, true, (n.a, ty), (n.b, r)).is_some() { return Some(UNIT) }
            // The template called an assignment trait, or a number gets a reference, for which Rust calls
            // one too. Even if this is scalar arithmetic, the receiver comes before the argument.
            if ty != STRING { self.p.nodes[id as usize].c = (self.plan.is_some() && self.planned(id).is_some() || self.is_reference(r)) as u32 }
            let b = self.node(n.b);
            // Rust then evaluates the left side first, as nobody expects.
            if b.kind == K::Ref && t != ERR && ty < STRUCT {
                let fix = Fix { description: "leave out `&`".into(), start: b.start, end: self.node(b.a).start, replacement: String::new() };
                self.report("unsupported", (b.start, b.end), "leave out the `&` before a number".into(), Some(fix));
                return Some(UNIT);
            }
            self.operator(n.a, n.op, "=", (n.start, n.end), (n.a, ty), (n.b, t));
            // That was refused, and nothing else is to be said of it.
            if self.is_reference(ty) {
                self.c.tys[n.a as usize] = ERR;
                return Some(UNIT);
            }
            None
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
        let branch_exp = match exp { Exp::Elem(_) | Exp::Like(_) => exp, _ => want.map_or(Exp::None, Exp::Has) };
        let (mut ty, mut functions) = (NEVER, false);
        // Whether every branch so far diverges, and whether that settles the whole.
        let (mut all, mut diverges) = (true, false);
        let (mut cur, mut rest, mut counted) = (id, None, None::<Box<Vec<_>>>);
        loop {
            let n = self.node(cur);
            let base = self.scope.len();
            self.diverges = false;
            self.condition(n.a);
            // In a copy of the library's, what this type never does need not be looked at.
            if let Some(plan) = self.plan && self.tt.frame.std && let Some(k) = self.decided(n.a) {
                let part = if k != 0 { n.b } else { n.c };
                if !plan.closures.is_empty() { if k == 0 { self.leave_out(plan, cur, 0, n.b) } else if n.c != NONE { rest = Some((plan, cur, n.c)) } }
                self.p.nodes[cur as usize] = Node { kind: if part == NONE { K::Unit } else { K::Block }, op: 0, flags: 0, a: 0, b: 0, c: part, ..n };
                let t = if part == NONE { UNIT } else { self.expr(part, branch_exp) };
                all &= self.diverges && n.c != NONE;
                ty = if n.c == NONE { UNIT } else { self.branch(id, part, t, ty, want) };
                self.c.tys[cur as usize] = ty;
                if let Some((plan, cur, part)) = rest { self.leave_out(plan, cur, 2, part) }
                break;
            }
            diverges |= all && self.diverges;
            self.diverges = false;
            let before = (self.is_template && self.tt.frame.std).then(|| self.counts());
            let t = self.expr(n.b, branch_exp);
            all &= self.diverges;
            if let Some(before) = before { counted.get_or_insert_default().push((cur, before, self.counts())) }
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
            if want.is_none() && self.differ(t, ty) { functions = true } else { ty = self.branch(id, n.b, t, ty, want) }
            let e = self.node(n.c);
            if e.kind == K::If && e.flags & PAREN == 0 { cur = n.c; continue }
            self.diverges = false;
            let t = self.expr(n.c, branch_exp);
            all &= self.diverges;
            if want.is_none() && self.differ(t, ty) { functions = true } else { ty = self.branch(id, n.c, t, ty, want) }
            if functions { ty = self.chained(id) }
            break;
        }
        self.diverges = diverges || all;
        if let Some(counted) = counted { self.count(*counted) }
        if ty == NEVER { self.assumed(exp) } else { ty }
    }
    /// What is in the branches of an `if`, and after them.
    #[cold]
    #[inline(never)]
    fn count(&mut self, parts: Vec<(u32, (u32, u32), (u32, u32))>) {
        let end = self.counts();
        for (cur, a, b) in parts { if end != a { self.c.ifs.push((cur, [b.0 - a.0, b.1 - a.1, end.0 - b.0, end.1 - b.1])) } }
    }
    /// How many variables and closures there are so far.
    fn counts(&self) -> (u32, u32) { (self.c.decls.len() as u32, self.c.inner.len() as u32 + self.c.passed) }
    /// A copy does not look at `part`, a branch of the `if` with this number. `from`: where `Plan::ifs` has what is in there.
    fn leave_out(&mut self, plan: &Plan, cur: u32, from: usize, part: u32) {
        if let Some((_, n)) = plan.ifs.iter().find(|i| i.0 == cur) {
            for _ in 0..n[from] { self.c.decls.push(Decl { start: 0, end: 0, hash: HIDDEN, ty: UNIT, mutable: false, init: true, mem: false, fixed: false }) }
            self.c.passed += n[from + 1];
        }
        // The names in there stand for nothing.
        let of = self.node(part);
        for n in &mut self.p.nodes[..=part as usize] { if of.start <= n.start && n.end <= of.end { n.kind = K::Unit } }
    }

    /// The value of an expression that asks for nothing but `kind_of`, `loud` and the like.
    fn decided(&mut self, id: u32) -> Option<u64> {
        let n = self.node(id);
        Some(match n.kind {
            K::Lit => n.a as u64 | (n.b as u64) << 32,
            K::Raw if n.op == special::KIND_OF => {
                let t = self.c.tys[n.a as usize];
                if self.tt.any(&self.tt.vars, t, &|t| t == ERR || is_var(t) || is_param(t)) { return None }
                self.tt.kind_of(&self.tt.vars, t) | self.tt.fused(t)
            }
            K::Raw if n.op == special::UNWINDS => pon_ir::cleanup() as u64,
            K::Raw if (special::LOUD..=special::IN_PLACE).contains(&n.op) => {
                let t = self.c.tys[n.a as usize];
                if self.tt.any(&self.tt.vars, t, &|t| t == ERR || is_var(t) || is_param(t)) { return None }
                self.tt.answer(&self.tt.vars, n.op, self.tt.vars.settle(t)) as u64
            }
            K::Not => (self.decided(n.a)? == 0) as u64,
            K::And => if self.decided(n.a)? == 0 { 0 } else { self.decided(n.b)? },
            K::Or => if self.decided(n.a)? != 0 { 1 } else { self.decided(n.b)? },
            K::Bin => {
                let a = self.decided(n.a)?;
                let b = self.decided(n.b)?;
                const AND: u8 = BinOp::And as u8;
                match n.op { AND => a & b, CMP => (a == b) as u64, op if op == CMP + 1 => (a != b) as u64, _ => return None }
            }
            _ => return None,
        })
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

    /// Has it a type of its own, or is it a pointer to a function?
    fn is_function(&self, t: Tv) -> bool { self.tt.as_struct(t).is_some_and(|s| !s.object && s.closure.is_some()) }
    fn differ(&mut self, a: Tv, b: Tv) -> bool { let (x, y) = (self.res(a), self.res(b)); self.differ_as_references(x, y) || self.differ_as_functions(a, b) }
    /// Are they two different references, or a `Box<T>` and a `Box<dyn Trait>`, so that one may turn into the other?
    fn differ_as_references(&self, a: Tv, b: Tv) -> bool {
        if a == b || a < STRUCT && a != REF_STR || b < STRUCT && b != REF_STR { return false }
        let ((a, x), (b, y)) = if let (Some(a), Some(b)) = (self.pointee(a), self.pointee(b)) { ((a.0 as u32, a.1), (b.0 as u32, b.1)) }
            else if let (Some(a), Some(b)) = (self.tt.owner(a), self.tt.owner(b)) && a.0 == b.0 { ((0, a.1), (0, b.1)) }
            else { return false };
        a != b || !self.same_head(x, y)
    }
    /// Are they built alike as far as one can see without what is in them?
    fn same_head(&self, x: Tv, y: Tv) -> bool {
        if x == y || self.is_unknown(x) || self.is_unknown(y) { return true }
        // Of a number, the size may not be known yet.
        if is_var(x) || is_var(y) { return x < STRUCT && y < STRUCT }
        match (self.tt.as_struct(x), self.tt.as_struct(y)) {
            (Some(x), Some(y)) => x.sym == y.sym && x.object == y.object && (x.object || x.closure.is_none()),
            (None, None) => self.tt.kind(x).is_some_and(|k| Some(k) == self.tt.kind(y)),
            _ => false,
        }
    }
    /// Can such a value turn into the other one, as far as their outer types say?
    #[cold]
    fn leads(&mut self, from: Tv, to: Tv) -> bool {
        if let (Some((_, x)), Some((_, o))) = (self.tt.owner(from), self.tt.owner(to)) {
            return !self.tt.is_unsized(x) && (self.tt.is_object(o) || self.tt.kind(x) == Some(Kind::Array) && self.tt.kind(o) == Some(Kind::Slice));
        }
        let (Some((a, mut x)), Some((b, y))) = (self.pointee(from), self.pointee(to)) else { return false };
        if a == Kind::Ref && b == Kind::RefMut { return false }
        if self.tt.is_object(y) && !self.tt.is_unsized(x) { return true }
        if self.tt.kind(x) == Some(Kind::Array) && self.tt.kind(y) == Some(Kind::Slice) { return true }
        for _ in 0..crate::MAX_LEVELS {
            if self.same_head(x, y) { return true }
            x = match self.pointee(x) {
                Some((Kind::Ref, _)) if b == Kind::RefMut => return false,
                Some((_, next)) => next,
                None => match self.led_to(x) {
                    Some(next) => next,
                    None if x == STRING => return y == STR,
                    None if self.tt.kind(x) == Some(Kind::Vec) => return self.tt.kind(y) == Some(Kind::Slice),
                    None => {
                        let name = |t: Tv| self.tt.as_struct(t).filter(|s| instance::is_std(s.sym)).map(|s| self.sigs.name(s.sym));
                        return matches!((name(x), name(y)), (Some("PathBuf"), Some("Path")) | (Some("OsString"), Some("OsStr")));
                    }
                }
            };
        }
        false
    }
    /// One value more, of type `f`, stands beside those `before`, of type `w`, and they are different references. As in rustc, it turns into
    /// the type of those, or else all of them into its type if none of them has turned yet. Gives the common type.
    #[cold]
    #[inline(never)]
    fn lower_all(&mut self, before: &[u32], node: u32, f: Tv, w: Tv) -> Tv {
        let Some(&first) = before.first() else { return if self.turn(node, f, w) { w } else { ERR } };
        if self.leads(f, w) || self.bent.contains(&first) || !self.leads(w, f) {
            self.bent.push(first);
            return if self.turn(node, f, w) { w } else { ERR };
        }
        self.bent.push(first);
        for &i in before {
            let t = self.res(self.c.tys[i as usize]);
            if t != NEVER && !self.turn(i, t, f) { return ERR }
        }
        f
    }
    /// This value is wanted as a `to`, which was not known when it was looked at.
    #[cold]
    fn turn(&mut self, node: u32, t: Tv, to: Tv) -> bool {
        self.c.stay.retain(|i| *i != node);
        // The value of a block has left its place before it turns into another reference.
        if self.tt.kind(t) == Some(Kind::RefMut) && self.is_reference(to) && self.tt.kind(to) != Some(Kind::RefMut) && self.node(node).kind == K::Block {
            let inner = self.behind(t);
            self.star(node);
            let t = self.tt.def(Kind::Ref, inner, 0);
            self.wrap(node, K::Ref, t);
            return self.coerce(node, t, to);
        }
        self.coerce(node, t, to)
    }
    /// The values of the `match` that stand before this one.
    #[cold]
    fn values_before(&self, whole: u32, node: u32) -> Vec<u32> {
        // For values of `break`, rustc wants the type of the first one.
        if whole == NONE { return vec![] }
        let n = self.node(whole);
        if n.kind != K::Match { return vec![] }
        (0..n.c).map(|i| self.p.extra[(n.b + 3 * i + 2) as usize]).take_while(|i| *i != node).collect()
    }
    /// The same function by its name is of one type, if its types can be the same.
    fn differ_as_functions(&mut self, a: Tv, b: Tv) -> bool {
        let (a, b) = (self.res(a), self.res(b));
        a != b && self.is_function(a) && self.is_function(b) && !self.tt.fits_type(a, b)
    }
    /// Different functions, or closures that keep nothing, become pointers to functions: the values `before`, of type `w`
    /// or `!`, and then those of type `f`. The callers know that they differ, and that `w` is no pointer.
    #[cold]
    fn both_called(&mut self, before: &[u32], after: &[u32], f: Tv, w: Tv) -> Option<Tv> {
        let to = if self.tt.is_pointer(f) { f } else {
            // It has the lifetimes of the first one, which the others must be good enough for.
            let ((params, ret), other) = (self.tt.called_as(w)?, self.tt.called_as(f)?);
            let _ = self.unify(other.0, params) && self.unify(other.1, ret);
            let Ok(binds) = self.lives_of(w).and_then(|b| if b != 0 && (self.is_open(params) || self.is_open(ret)) { Err(Trouble::Blocked) } else { Ok(b) }) else {
                let m = "the lifetimes of these functions are too involved for a type that nobody wrote; say it, as in `let f: fn(&str) -> &str = ..`";
                self.report("unsupported", self.span(after[0]), m.into(), None);
                return Some(ERR);
            };
            let binds = self.tt.number(binds);
            self.tt.pointer(vec![params, ret, binds])
        };
        for &i in before.iter().chain(after) {
            let t = self.res(self.c.tys[i as usize]);
            if t != NEVER && (!self.coerce(i, t, to) || to == f && !self.lives_alike(i, t, to)) { return Some(ERR) }
        }
        Some(to)
    }
    /// The values of `if`, `else if` and `else` are functions. As in rustc, the last two come first, and then the one before.
    #[cold]
    fn chained(&mut self, mut id: u32) -> Tv {
        let mut all = vec![];
        loop {
            let n = self.node(id);
            all.push(n.b);
            let e = self.node(n.c);
            if e.kind != K::If || e.flags & PAREN != 0 { all.push(n.c); break }
            id = n.c;
        }
        let mut to = NEVER;
        for k in (0..all.len()).rev() {
            let t = self.res(self.c.tys[all[k] as usize]);
            self.stays(all[k], t);
            if t == NEVER || t == to || self.is_function(t) && self.is_function(to) && !self.differ_as_functions(t, to) { continue }
            to = if to == NEVER { t }
                else if self.differ_as_references(to, t) {
                    if !self.leads(to, t) { if self.turn(all[k], t, to) { to } else { ERR } } else {
                        for &i in &all[k + 1..] {
                            let f = self.res(self.c.tys[i as usize]);
                            if f != NEVER && !self.turn(i, f, t) { return ERR }
                        }
                        t
                    }
                }
                else if self.tt.is_pointer(t) && self.is_function(to) {
                    for &i in &all[k + 1..] {
                        let f = self.res(self.c.tys[i as usize]);
                        if f != NEVER && !(self.coerce(i, f, t) && self.lives_alike(i, f, t)) { return ERR }
                    }
                    t
                }
                else if !self.tt.is_pointer(t) && self.differ_as_functions(to, t) && let Some(to) = self.both_called(&all[k..k + 1], &all[k + 1..], to, t) { to }
                else if self.coerce(all[k], t, to) && self.lives_alike(all[k], t, to) { to } else { ERR };
            if to == ERR { break }
        }
        to
    }
    /// The lifetimes that a function or closure of this type binds, see `Types::own_lives`.
    fn lives_of(&mut self, t: Tv) -> Result<u64, Trouble> {
        let Some(k) = self.c.inner.iter().rposition(|i| i.ty == t) else { return Ok(0) };
        let i = self.c.inner[k].clone();
        let made = self.c.calls.iter().rev().find(|c| c.node == i.body).map(|c| (c.sym, c.env.clone()));
        self.tt.own_lives(self.p, &i, made)
    }
    /// Where several values become one pointer to a function, rustc takes only those that bind just the same lifetimes. A
    /// closure can be good for more of them.
    fn lives_alike(&mut self, node: u32, found: Tv, to: Tv) -> bool {
        let (f, w) = (self.res(found), self.res(to));
        if f == w || self.tt.in_copy || !self.tt.is_pointer(w) || self.tt.called_as(f).is_none() { return true }
        let pointed = |c: &Self, t: Tv| c.tt.as_struct(t).and_then(|s| c.tt.number_of(c.tt.vars.find(s.args[2]))).unwrap_or(0);
        let has = if self.tt.is_pointer(f) { Ok(pointed(self, f)) } else if self.c.inner.iter().rev().any(|i| i.named && i.ty == f) { self.lives_of(f) } else { return true };
        if has.is_ok_and(|b| b == pointed(self, w)) { return true }
        let m = format!("the lifetimes in this function are not linked just as in the `{}` before it; say the type of this one, or write a closure that calls it", self.show(w));
        self.report("type-mismatch", self.span(node), m, None);
        false
    }
    /// Combine the type of one more branch of `whole` with that of the earlier ones.
    fn branch(&mut self, whole: u32, node: u32, t: Tv, so_far: Tv, want: Option<Tv>) -> Tv {
        if let Some(w) = want {
            // The value of a block has that type already when it leaves the block.
            let block = self.node(node).kind == K::Block;
            if self.coerce(node, t, w) && so_far != NEVER && w >= STRUCT && !block { self.lives_alike(node, t, w); }
            return if t == NEVER { so_far } else { w };
        }
        self.stays(node, self.res(t));
        if so_far == NEVER || t == NEVER { return if t == NEVER { so_far } else { t } }
        // Nothing says which type is wanted, so a `&mut` is not lent but moved.
        let (f, w) = (self.res(t), self.res(so_far));
        if self.tt.called_as(w).is_some() {
            if whole != NONE && let n = self.node(whole) && n.kind == K::Match && !self.tt.is_pointer(w) && self.differ_as_functions(f, w) {
                let before: Vec<u32> = (0..n.c).map(|i| self.p.extra[(n.b + 3 * i + 2) as usize]).take_while(|i| *i != node).collect();
                if let Some(to) = self.both_called(&before, &[node], f, w) { return to }
            }
            if self.tt.is_pointer(w) && f != NEVER { return if self.coerce(node, f, w) && self.lives_alike(node, f, w) { w } else { ERR } }
        }
        // Earlier arms can forget auto traits without changing their vtable.
        if let (Some(x), Some(y)) = (self.tt.boxed(w), self.tt.boxed(f))
            && let (Some(a), Some(b)) = (self.tt.as_struct(x), self.tt.as_struct(y))
            && a.object && b.object && a.sym == b.sym && a.markers != b.markers && b.markers & !a.markers == 0
            && a.args.len() == b.args.len() && a.args.iter().zip(&b.args).all(|(&x, &y)| self.tt.same(x, y)) {
            return f
        }
        if self.differ_as_references(f, w) {
            let before = self.values_before(whole, node);
            return self.lower_all(&before, node, f, w);
        }
        if self.tt.kind(w) == Some(Kind::RefMut) && self.tt.kind(f) == Some(Kind::RefMut) {
            if !self.unify(f, w) { self.mismatch(node, f, w, false) }
        } else {
            // A bare break contributes unit, not the type of the break node.
            self.coerce(node, t, so_far);
        }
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

    fn for_loop(&mut self, id: u32, n: Node) -> Tv {
        if n.op == range::OTHER && (self.is_planned_loop(id) || !self.simple_head(n.b)) { return self.for_items(id, n) }
        let at = n.a as usize;
        let [s, e, _, to, fs, ..]: [u32; 8] = std::array::from_fn(|k| self.p.extra[at + k]);
        let pair = fs != NONE;
        let (mut first, ty) = (ERR, if n.op != range::OTHER { self.range(n.b, to) } else { ERR });
        let mut item = ty;
        if n.op != range::OTHER {
            if pair && ty != ERR { self.no_pair(n.b) }
        } else {
            let found = self.head(n.b);
            let Some((head, found)) = found else {
                if self.ready.is_empty() { self.for_body(n, ERR, ERR); return UNIT }
                return self.for_items(id, n);
            };
            item = found;
            if head.enumerate || head.over == Over::CharIndices { first = USIZE }
            if pair != (first != ERR) && item != ERR { if pair { self.no_pair(n.b) } else { self.wants_pair((s, e)) } }
            if head.over == Over::Elements(By::Value) && self.tt.kind(self.res(self.c.tys[head.of as usize])) == Some(Kind::Array) {
                self.elements(head.of);
            }
            self.p.extra[at + 3] = self.c.heads.len() as u32;
            self.c.heads.push(head);
        }
        self.for_body(n, first, item)
    }
    /// The body of a loop, whose variables have these types.
    fn for_body(&mut self, n: Node, first: Tv, mut ty: Tv) -> Tv {
        let at = n.a as usize;
        let [s, e, hash, _, fs, fe, fhash, more] = std::array::from_fn(|k| self.p.extra[at + k]);
        let pair = fs != NONE;
        if more & BY_COPY != 0 && ty != ERR {
            let elem = self.behind(ty);
            if self.tt.kind(ty) != Some(Kind::Ref) || elem == STR || !self.tt.is_copy(&self.tt.vars, elem) {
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
            if pair && fs != s && more & FIRST_WILD == 0 && self.p.src(fs, fe) == self.p.src(s, e) {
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
        if let (Some(&(name, at, _)), Over::Elements(_)) = (steps.last(), h.over) && n.kind != K::Method {
            let m = format!("only what `.iter()` and the like give has `.{}()`", String::from_utf8_lossy(name));
            self.report("unknown-method", at, m, Some(insert(at.0, "iter().", "borrow the elements")));
            return None;
        }
        for &(name, _, arg) in steps.iter().rev() {
            match name {
                b"rev" => h.reverse = true,
                b"step_by" => {
                    let t = self.expr(arg, Exp::Has(USIZE));
                    self.coerce(arg, t, USIZE);
                    h.step = arg;
                }
                _ => h.enumerate = true,
            }
        }
        Some((h, item))
    }
    /// Is this something that loops go over directly, by the names in it? Ranges and elements can be
    /// gone through backwards, and only ranges in steps.
    fn simple_head(&self, id: u32) -> bool {
        let mut n = self.node(id);
        let mut steps = vec![];
        let name = |n: Node| { let [_, _, s, e, _] = self.name_before(n.b); self.p.src(s, e) };
        while n.kind == K::Method {
            let step = name(n);
            if !matches!(step, b"enumerate" | b"rev" | b"step_by") { break }
            // Another method of that name.
            if n.c != (step == b"step_by") as u32 { return false }
            steps.push(step);
            n = self.node(n.a);
        }
        let first = if n.kind == K::Method { name(n) } else { b"" };
        if n.kind == K::Range && (n.a == NONE || n.b == NONE || self.node(n.a).kind == K::Char) || n.kind == K::Method && !builtin::LOOPED.iter().any(|l| l.as_bytes() == first) { return false }
        let (range, words) = (n.kind == K::Range, matches!(first, b"chars" | b"char_indices" | b"bytes" | b"split" | b"split_whitespace" | b"lines"));
        let mut before: &[u8] = b"";
        for s in steps.into_iter().rev() {
            let fine = match s {
                b"rev" => before.is_empty() && !words && first != b"into_iter",
                b"step_by" => range && matches!(before, b"" | b"rev"),
                _ => before != b"enumerate" && first != b"char_indices",
            };
            if !fine { return false }
            before = s;
        }
        true
    }

    /// The type of the items of `h.of`, whose node is `n`. Sets `h.over`.
    fn head_items(&mut self, h: &mut Head, n: Node) -> Option<Tv> {
        self.c.needs_flow = true;
        if n.kind == K::Range {
            let t = self.range(n.a, n.b);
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
                let (whole, t) = (self.res(t), if matches!(over, Over::Elements(_)) { self.single(n.a) } else { self.single_text(n.a) });
                if t == ERR { return None }
                if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return None }
                let split = over == Over::Split(NONE);
                // What the program defines goes by its own rules.
                if !match over { Over::Elements(_) => self.tt.get(t).is_some_and(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array)), _ => self.is_text(t) } {
                    self.set_aside(n.a);
                    return None;
                }
                if over == Over::Elements(By::RefMut) { self.will_change(n.a) }
                if n.c != split as u32 { self.wrong_count((s, e), split as usize, n.c); return None }
                (h.over, h.of) = (over, n.a);
                if split && self.is_text(t) {
                    let a = self.p.extra[n.b as usize];
                    if !self.is_plain_pattern(a) { self.set_aside(n.a); return None }
                    h.over = Over::Split(a);
                    self.pattern(a);
                }
                if let Over::Elements(by) = over {
                    if let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array)) {
                        if by == By::Value && self.tt.is_ref(whole) { self.set_aside(n.a); return None }
                        self.needs_address(n.a);
                        return Some(self.item(d.elem, by));
                    }
                } else if self.is_text(t) {
                    return Some(match over { Over::Chars | Over::CharIndices => CHAR, Over::Bytes => U8, _ => REF_STR });
                }
                self.set_aside(n.a);
                return None;
            }
        }
        if n.kind == K::Ref {
            let t = self.any(h.of, Exp::None);
            let t = self.res(t);
            let d = self.tt.get(t)?;
            let list = self.tt.get(self.res(d.elem)).filter(|d| matches!(d.kind, Kind::Vec | Kind::Slice | Kind::Array));
            let Some(list) = list else { self.set_aside(h.of); return None };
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
        let Some(list) = list else { self.set_aside(h.of); return None };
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
        self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, elem);
    }

    fn loop_expr(&mut self, n: Node, exp: Exp) -> Tv {
        let want = match exp { Exp::Has(t) => Some(t), _ => None };
        self.push_loop(if n.op == FOR { LoopKind::While } else { LoopKind::Loop }, want);
        let t = self.expr(n.a, Exp::Has(UNIT));
        self.coerce(n.a, t, UNIT);
        let Some(l) = self.loops.pop() else { return ERR };
        self.diverges = !l.may_break;
        if n.op == FOR { return UNIT }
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
        let Some(at) = self.loop_of(n) else {
            if n.a != NONE { self.expr(n.a, Exp::None); }
            self.report("outside-loop", (n.start, n.end), "`break` outside of a loop".into(), None);
            return NEVER;
        };
        let l = self.loops[at];
        if l.kind != LoopKind::Loop {
            if n.a != NONE { self.expr(n.a, Exp::None); }
            if l.kind == LoopKind::WhileCond && n.op == 0 {
                self.jump_in_condition(n);
            } else if n.a != NONE {
                self.report("break-with-value", (n.start, n.end), "only `loop` can be given a value by `break`".into(), None);
            }
        }
        let mut ty = l.ty;
        if l.kind == LoopKind::Loop {
            // The first break decides the type when nothing around the loop does.
            let want = l.want.or(if ty == NEVER { None } else { Some(ty) });
            // Until the end of this, the node stands for the value that is left out.
            if n.a == NONE { self.c.tys[id as usize] = UNIT }
            let (node, t) = if n.a == NONE { (id, UNIT) } else { (n.a, self.expr(n.a, want.map_or(Exp::None, Exp::Has))) };
            // The value may itself contain a break: `break break 1`.
            ty = self.loops[at].ty;
            ty = self.branch(NONE, node, t, ty, l.want);
        }
        let reached = !self.diverges;
        let l = &mut self.loops[at];
        l.ty = ty;
        l.any_break = true;
        l.may_break |= reached;
        NEVER
    }
    /// The loop that a `break` or `continue` is for.
    fn loop_of(&self, n: Node) -> Option<usize> { self.loops.len().checked_sub(1 + n.b as usize) }

    fn return_expr(&mut self, n: Node) -> Tv {
        let ret = self.ret;
        if self.is_const {
            self.report("unsupported", (n.start, n.end), "`return` is not supported in constants; use `if`/`else` or move it into a `const fn`".into(), None);
        } else if n.a != NONE {
            let t = self.expr(n.a, if ret == NEVER { Exp::None } else { Exp::Has(ret) });
            self.coerce(n.a, t, ret);
        } else if ret != ERR && !self.unify(ret, UNIT) {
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
        let pieces: Vec<u32> = (args.end..args.end + n.c).map(|i| self.p.extra[i as usize]).filter(|p| p & PIECE == 0).collect();
        // Which of them say how wide something is, or how many digits it has?
        let counts: Vec<u32> = pieces.iter().map(|p| self.p.specs[(p >> SPEC) as usize]).flat_map(|f| [f.wide, f.exact]).collect();
        for i in args {
            let a = self.p.extra[i as usize];
            if counts.contains(&(i - n.a + 1)) {
                let t = self.expr(a, Exp::Has(USIZE));
                let mut t = self.res(t);
                while self.tt.is_ref(t) { self.star(a); t = self.behind(t) }
                self.coerce(a, t, USIZE);
            } else {
                let t = self.operand(a);
                let t = self.res(t);
                if t >= STRUCT && self.tt.is_unsized(t) { self.unsized_value(a, t, Exp::None); }
            }
        }
        self.heavy |= n.op != print::STDOUT;
        let pieces = if pieces.iter().any(|p| self.p.specs[(p >> SPEC) as usize].radix == b'p') { self.print_pointers(n, pieces) } else { pieces };
        for p in pieces {
            let a = self.p.extra[(n.a + (p & ((1 << SPEC) - 1))) as usize];
            let spec = self.p.specs[(p >> SPEC) as usize];
            let k = if spec.debug { Known::Debug } else { Known::Display };
            let t = self.print_type(a, k);
            if t == ERR || t == NEVER { continue }
            let digits = spec.digits.is_some() && spec == Spec { digits: spec.digits, ..Spec::default() } && self.is_float(t);
            // A 128-bit integer is written by several blocks.
            self.heavy |= is_128_ty(t) || !(spec.is_plain() && t != UNIT && (!self.tt.is_ref(t) && t < STRUCT || self.is_text(t)) || digits);
            let count = self.p.diags.len();
            self.printable(self.span(a), t, &spec);
            if self.p.diags.len() > count && spec.is_plain() && self.tt.is_debug(&self.tt.vars, t) {
                let fix = self.braces(n, self.span(a)).map(|at| insert(at, ":?", "print it for debugging"));
                self.p.diags[count].fix = fix;
            }
        }
        match n.op { print::STRING => STRING, print::PANIC => NEVER, print::ARGS => self.tt.named("::Arguments").unwrap_or(ERR), _ => UNIT }
    }
    /// `{:p}` writes the address in a reference, or to which one of the library's pointers leads. The argument
    /// becomes a raw pointer, for which `{:?}` does the same.
    #[cold]
    fn print_pointers(&mut self, n: Node, pieces: Vec<u32>) -> Vec<u32> {
        let arg = |p: u32| p & ((1 << SPEC) - 1);
        for i in n.a + n.b..n.a + n.b + n.c {
            let p = self.p.extra[i as usize];
            if p & PIECE != 0 || self.p.specs[(p >> SPEC) as usize].radix != b'p' { continue }
            let (a, spec) = (self.p.extra[(n.a + arg(p)) as usize], self.p.specs[(p >> SPEC) as usize]);
            let (t, at) = (self.res(self.c.tys[a as usize]), self.span(a));
            let new = self.p.spec_index(Spec { radix: 0, debug: true, ..spec });
            self.p.extra[i as usize] = arg(p) | new << SPEC;
            if t == ERR || t == NEVER || self.tt.raw_pointer(t).is_some() || self.tt.is_pointer(t) { continue }
            let other = pieces.iter().any(|q| arg(*q) == arg(p) && self.p.specs[(q >> SPEC) as usize].radix != b'p');
            let inner = self.tt.boxed(t).or_else(|| self.tt.shared_target(t)).filter(|_| self.tt.as_struct(t).is_some_and(|s| instance::is_std(s.sym)));
            let m = if self.is_unknown(t) { self.unknown_type(a); continue }
                else if !self.is_reference(t) && inner.is_none() { "`{:p}` is only for references, `Box`, `Rc` and pointers".to_string() }
                else if t == REF_STR || inner.or(self.pointee(t).map(|p| p.1)).is_some_and(|t| self.tt.is_unsized(t)) { "`{:p}` is not supported for what also has a length or a table; use `.as_ptr()`".into() }
                else if other { "one argument with `{:p}` and in another way as well is not supported; give it twice".into() }
                else if is_param(t) { "`{:p}` is not supported here".into() } else {
                    let mut t = t;
                    if let Some(inner) = inner {
                        self.star(a);
                        t = self.tt.def(Kind::Ref, inner, 0);
                        self.wrap(a, K::Ref, t);
                    }
                    let elem = self.behind(t);
                    self.lend_raw(a, t, elem, false);
                    let raw = self.tt.raw_const(elem);
                    self.wrap(a, K::Raw, raw);
                    self.p.nodes[a as usize] = self.pointer_op(self.node(a), special::PTR_CAST);
                    continue
                };
            self.report(if m.contains("not supported") { "unsupported" } else { "not-printable" }, at, m, None);
            self.c.tys[a as usize] = ERR;
        }
        (n.a + n.b..n.a + n.b + n.c).map(|i| self.p.extra[i as usize]).filter(|p| p & PIECE == 0).collect()
    }
    /// Unwrap references on a printed argument, stopping at one that implements `k` directly.
    fn print_type(&mut self, id: u32, k: Known) -> Tv {
        if self.sigs.has_ref_impl(Known::Display, self.tt.tests) || self.sigs.has_ref_impl(Known::Debug, self.tt.tests) {
            loop {
                let t = self.res(self.c.tys[id as usize]);
                if !self.tt.is_ref(t) { break }
                if self.tt.written(&self.tt.vars, t, k) {
                    if let Node { kind: K::Ref, a, .. } = self.node(id) { self.fix_address(a) }
                    return t;
                }
                if self.tt.written(&self.tt.vars, t, Known::Display) || self.tt.written(&self.tt.vars, t, Known::Debug) {
                    if let Node { kind: K::Ref, a, .. } = self.node(id) { self.fix_address(a) }
                }
                let to = self.behind(t);
                if !self.is_reference(to) { break }
                self.star(id);
            }
        }
        self.single(id)
    }

    /// Where the `}` stands of a value written in the text at `a`, or by the first `{}` if
    /// there is only one.
    #[cold]
    fn braces(&self, n: Node, a: (u32, u32)) -> Option<u32> {
        let text = self.p.raw(n.start, n.end);
        let after = |at: u32| self.p.raw(at, at + 1) == b"}";
        if self.p.raw(a.0 - 1, a.0) == b"{" && after(a.1) { return Some(a.1) }
        let mut found = text.windows(2).enumerate().filter(|(_, w)| *w == b"{}").map(|(i, _)| n.start + i as u32 + 1);
        found.next().filter(|_| found.next().is_none())
    }

    /// Require that a value of type `t`, no reference, can be written in this way.
    fn printable(&mut self, at: (u32, u32), t: Tv, f: &Spec) {
        if self.is_early(t) { return self.waits.push((Wait::Print(*f), at, t)) }
        if matches!(f.radix, b'e' | b'E') {
            if self.is_int(t) || self.is_float(t) || self.is_unknown(t) || self.operates(radix_trait(f.radix), "fmt", &[t]).is_some() { return }
            let m = format!("`{{:{}}}` is for numbers and what implements `std::fmt::{}`, and this is `{}`", f.radix as char, radix_trait(f.radix), self.show(t));
            return self.report("not-printable", at, m, None);
        }
        if f.radix != 0 && !f.debug {
            if self.is_int(t) || self.is_unknown(t) || !self.is_float(t) && self.operates(radix_trait(f.radix), "fmt", &[t]).is_some() { return }
            let m = format!("`{{:{}}}` is for integers and what implements `std::fmt::{}`, and this is `{}`", f.radix as char, radix_trait(f.radix), self.show(t));
            return self.report("not-printable", at, m, None);
        }
        if !f.debug {
            if self.tt.finds(t, Known::Display) { return }
            let m = if t == UNIT { "a `()` value cannot be printed with `{}`".to_string() } else if self.tt.is_debug(&self.tt.vars, t) {
                format!("a `{}` cannot be printed with `{{}}`; use `{{:?}}`", self.show(t))
            } else {
                format!("a `{}` cannot be printed; implement `std::fmt::Display` for it, or derive `Debug` and use `{{:?}}`", self.show(t))
            };
            return self.report("not-printable", at, m, None);
        }
        if !self.tt.finds(t, Known::Debug) {
            // Rust prints where the function is.
            if self.is_function_in(t) { return self.report("unsupported", at, format!("a `{}` cannot be printed, because pointers to functions are not printed yet", self.show(t)), None) }
            let m = format!("a `{}` cannot be printed, because something in it does not derive `Debug`", self.show(t));
            self.report("not-printable", at, m, None);
        }
    }
    /// Is it a pointer to a function that keeps `t` from being printed?
    #[cold]
    fn is_function_in(&self, t: Tv) -> bool {
        let part = self.blame(t, |tt, v, t| tt.is_debug(v, t));
        self.tt.is_pointer(part) || self.tt.as_struct(part).is_some_and(|s| s.closure.is_none() && s.args.iter().any(|a| self.tt.is_pointer(self.res(*a))))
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
        self.assert_types(n, id, self.res(l), self.res(r));
    }

    fn assert_types(&mut self, n: Node, id: u32, lt: Tv, r: Tv) {
        let mut rt = self.compared_with(lt, r, false);
        // The macro has only a `&` to the right side, and what is behind that cannot be lent by `&mut`.
        let lent = self.tt.kind(rt) == Some(Kind::RefMut) && self.tt.raw_pointer(lt).is_some_and(|p| p.1);
        if rt != lt && !lent && self.tt.raw_pointer(lt).is_some() && (self.tt.is_ref(rt) || self.tt.raw_pointer(rt).is_some()) && self.coerce(n.b, rt, lt) {
            if self.tt.is_ref(rt) && n.c != NONE && self.p.nodes[n.c as usize].flags & ASG != 0 { self.report("unsupported", self.span(n.c), "a message that changes something, where a raw pointer is compared with a reference".into(), None) }
            rt = self.res(lt)
        }
        if self.comparison_waits(lt, rt, false) {
            if self.last { self.unknown_type(n.b) } else { self.open.push((id, UNIT)) }
            return;
        }
        let rt = self.res(rt);
        if self.number_waits(CMP, false, lt, rt) { return self.open.push((id, UNIT)) }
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
        let before = self.p.diags.len();
        if lt >= STRUCT || rt >= STRUCT {
            // This says so where the two are not numbers, and leaves the node to be an assertion.
            if let Ok((a, b)) = self.comparison(id, CMP, whole, (n.a, lt), (n.b, rt)) && !self.unify(b, a) { self.mismatch(n.b, rt, lt, false) }
            self.p.nodes[id as usize].kind = K::AssertCmp;
        } else if lt == UNIT && rt == UNIT { self.p.nodes[id as usize].kind = K::AssertCmp } else if !self.unify(rt, lt) {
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
        if self.is_early(t) { return self.waits.push((Wait::Debug, at, t)) }
        if self.tt.finds(t, Known::Debug) { return }
        let m = format!("`{}` must derive `Debug` to be compared here, because a failure prints it", self.show(t));
        self.report("not-printable", at, m, None);
    }
}

/// The trait for `{:x}` and the like.
pub(crate) fn radix_trait(radix: u8) -> &'static str {
    match radix { b'x' => "LowerHex", b'X' => "UpperHex", b'o' => "Octal", b'b' => "Binary", b'e' => "LowerExp", _ => "UpperExp" }
}
/// A fix that writes another name.
fn use_instead(at: (u32, u32), name: String) -> Fix {
    Fix { description: format!("use `{name}`"), start: at.0, end: at.1, replacement: name }
}

/// The machine type of what is a number or bool.
pub fn scalar(t: Tv) -> Ty { if t < PRIMS { machine(t) } else { Ty::Unit } }

#[test]
fn operator_tables() {
    use pon_ir::{BinOp::*, CmpOp::*, Inst};
    let binary = [
        ("+", Add, "Add"), ("-", Sub, "Sub"), ("*", Mul, "Mul"), ("/", Div, "Div"), ("%", Rem, "Rem"),
        ("&", And, "BitAnd"), ("|", Or, "BitOr"), ("^", Xor, "BitXor"), ("<<", Shl, "Shl"), (">>", Shr, "Shr"),
    ];
    let comparisons = [("==", Eq), ("!=", Ne), ("<", Lt), ("<=", Le), (">", Gt), (">=", Ge)];
    assert_eq!(binary.len(), CMP as usize);
    for (i, &token) in OPS.iter().enumerate() {
        let src = format!("fn f(a:i32,b:i32)->{} {{ a {token} b }}", if i < binary.len() { "i32" } else { "bool" });
        let item = crate::scan(&src).unwrap().remove(0);
        let mut sigs = Sigs::new();
        let sym = sigs.intern("f");
        sigs.set(sym, Some(item.sig.clone()));
        let ir = crate::lower_fn(&src, &item, &sigs).unwrap().ir;
        if let Some(&(text, want, name)) = binary.get(i) {
            assert_eq!(token, text);
            assert!(ir.insts.iter().any(|v| matches!(v, Inst::Bin { op, .. } if *op == want)), "{token}");
            let (trait_name, method) = instance::OPERATORS[i];
            assert_eq!(trait_name, name);
            assert_eq!(method, name.to_lowercase());
            for (suffix, end, offset) in [("", "", 0), ("Assign", "_assign", binary.len())] {
                let full = format!("{name}{suffix}");
                assert_eq!(instance::operator(instance::std_item(&full).unwrap().0), Some(i + offset));
                assert!(instance::std_item(&format!("{full}::{method}{end}")).is_some());
            }
        } else {
            let (text, want) = comparisons[i - binary.len()];
            assert_eq!(token, text);
            assert!(ir.insts.iter().any(|v| matches!(v, Inst::Cmp { op, .. } if *op == want)), "{token}");
        }
    }
}
