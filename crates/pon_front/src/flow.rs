//! What depends on the order things run in: initialisation, moves, borrows and
//! mutability. Mirrors rustc's borrow checker.
//!
//! The walk follows evaluation order, and writes what happens into a graph of blocks:
//! what was moved or given a value depends on all paths to a place, so `Graph::solve`
//! looks at that at the end. As in rustc, code that nothing reaches is not checked.
//!
//! In most functions no reference outlives the call it is made for. Then the borrows
//! are a stack, which shows at once that nothing is wrong. If references are kept, or
//! the stack shows that something may be wrong, the walk is done in full: it also
//! notes each loan and use of a reference, and `loans` finds out how long each lasts.
use crate::builtin::{self as method, Gives, METHODS, Takes};
use crate::check::{By, Checked, Over};
use crate::parse::*;
use crate::scan::insert;
use crate::types::*;
use crate::{FnSig, Sig, Type, diag, diag_fix};
use loans::{Goal, How, LOOP, Loans};
use pon_ir::{Diag, Fix, SymId};

mod loans;
mod taking;

/// A step from a value to a part of it; anything smaller is a field's number.
const INDEX: u32 = u32::MAX;
const DEREF: u32 = u32::MAX - 1;

#[derive(Clone)]
struct Place {
    /// A declaration, a temporary value with a number after theirs, or NONE for one that
    /// needs no name.
    root: u32,
    steps: Vec<u32>,
    /// How many steps lead to a vector or range, which Rust reaches by calling a function.
    /// So a change of it borrows the whole before the index is evaluated.
    called: Option<u32>,
    /// It is reached through a `&mut` that is written in the expression.
    exclusive: bool,
    /// It is reached through a `&`, or a method that gives one.
    frozen: bool,
    /// It is reached through a reference that others may have too, so it cannot change.
    shared: bool,
    /// The region of the last reference it is reached through.
    via: u32,
    /// The region of the value of `root`.
    value: u32,
    /// It is, or is part of, a field or element, and the references in those last for ever.
    still: bool,
}
impl Place {
    fn new(root: u32, steps: Vec<u32>) -> Place {
        Place { root, steps, called: None, exclusive: false, frozen: false, shared: false, via: NONE, value: NONE, still: false }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Shared,
    Mut,
    /// Rust's two-phase borrow: only reads the place until the call begins.
    Waiting,
}
/// Something that a call, operator or loop holds. `region` and `loan`, if any, are for the
/// walk in full, and the rest is for the other.
struct Borrow { place: Place, kind: Kind, region: u32, loan: u32 }

#[derive(Clone, Copy, PartialEq)]
enum Access { Read, Write, Move, Borrow }

/// A variable, or a field of another path, that can be without a value.
struct Path { decl: u32, field: u32, first: u32, next: u32 }

/// Changes to and demands on paths, regions and loans, in the order they happen.
#[derive(Clone, Copy)]
enum Event {
    /// Declared without a value.
    Declare(u32),
    Move(u32),
    Set(u32),
    /// The whole of it must have a value, at this place in the text.
    Need(u32, (u32, u32)),
    /// What it is a part of must have a value.
    NeedAround(u32, (u32, u32)),
    /// It must never have had a value.
    Once(u32, (u32, u32)),
    /// A region gets a new value. That comes before the use of what it is made from, so
    /// that nothing ends in between.
    Def(u32),
    Use(u32, (u32, u32)),
    Issue(u32),
    /// A two-phase loan begins in earnest.
    Start(u32),
    /// An access, by number.
    Check(u32),
}

struct Block { start: u32, end: u32, to: [u32; 2], used: bool }
struct Turn {
    /// Where `continue` and `break` go.
    head: u32, exit: u32,
    /// The variables in scope from this one on are those of one turn.
    scope: usize,
    /// The region and type of its value.
    value: u32, ty: Tv,
}

struct Flow<'p, 'a, 's> {
    p: &'p Parser<'a>,
    c: &'p Checked,
    body: u32,
    tt: &'p Types<'s>,
    diags: Vec<Diag>,
    paths: Vec<Path>,
    /// The path of each declaration, or NONE if it always has a value.
    path_of: Vec<u32>,
    events: Vec<Event>,
    blocks: Vec<Block>,
    /// Blocks in the order they were begun.
    order: Vec<u32>,
    dead: bool,
    borrows: Vec<Borrow>,
    loops: Vec<Turn>,
    /// Every move: the variable, where it stands, and whether it could be cloned.
    moves: Vec<(u32, (u32, u32), bool)>,
    /// Declarations whose missing `mut` is reported.
    told: Vec<u32>,
    /// Look at loans too.
    full: bool,
    /// Without that: something is wrong, or seems so.
    clash: bool,
    l: Loans,
    /// The region of each declaration, or NONE.
    regions: Vec<u32>,
    /// The number of the next temporary value.
    temp: u32,
    /// Variables and temporary values in scope.
    scope: Vec<u32>,
    /// Temporary values that last as long as the variable being declared.
    lasting: Vec<u32>,
    /// Expressions that become a part of the result, and the parameters that this part may
    /// borrow from, if the parts differ in that.
    due: Vec<(u32, u8)>,
    /// The result of the last call whose parts differ in what they borrow from, with the
    /// regions of the value and of the error in it.
    halves: Option<(u32, [u32; 2])>,
    /// What the pattern before the current guard binds.
    guarded: Vec<u32>,
    /// The line of the file that the function's text starts on.
    first_line: u32,
}

pub fn check(p: &mut Parser, c: &Checked, tt: &Types, body: u32, first_line: u32) {
    let mut f = walk(p, c, tt, body, first_line, c.keeps);
    if f.clash { f = walk(p, c, tt, body, first_line, true) }
    let mut diags = f.diags;
    // After other errors, only what does not depend on them is worth telling.
    if !p.diags.is_empty() { diags.retain(|d| matches!(d.code, "missing-mut" | "immutable-reference")) }
    p.diags.extend(diags);
}

fn walk<'p, 'a, 's>(p: &'p Parser<'a>, c: &'p Checked, tt: &'p Types<'s>, body: u32, first_line: u32, full: bool) -> Flow<'p, 'a, 's> {
    let mut f = Flow {
        p, c, body, tt, diags: vec![], paths: vec![], path_of: vec![], events: vec![], blocks: vec![], order: vec![],
        dead: true, borrows: vec![], loops: vec![], told: vec![], moves: vec![],
        full, clash: false, l: Loans::default(), regions: vec![], temp: c.decls.len() as u32, scope: vec![], lasting: vec![], due: vec![], halves: None, guarded: vec![], first_line,
    };
    for (i, d) in c.decls.iter().enumerate() {
        let t = c.vars.settle(d.ty);
        let tracked = !d.init || !tt.is_copy(&c.vars, t) && (full || !tt.is_ref(t));
        f.path_of.push(if tracked { f.paths.len() as u32 } else { NONE });
        if tracked { f.paths.push(Path { decl: i as u32, field: NONE, first: NONE, next: NONE }) }
    }
    let entry = f.label();
    f.blocks[entry as usize].used = true;
    f.place(entry);
    if full {
        for i in [NONE, NONE] { f.l.region(i, false); }
        for (i, d) in c.decls.iter().enumerate() {
            let r = f.region(c.vars.settle(d.ty), i as u32);
            f.regions.push(r);
            if i >= c.params { continue }
            f.scope.push(i as u32);
            if r != NONE { f.l.param(i as u32, r, c.same.get(i).is_some_and(|s| *s != 0)) }
        }
        for (i, d) in c.decls.iter().enumerate() { f.lasting_texts(f.regions[i], c.vars.settle(d.ty), (d.start, d.end)) }
    }
    if full { f.expect(body, &c.each) }
    // No function returns a `&&str`, but one that is given turns into a `&str`.
    let value = f.given(body, REF_STR);
    f.leave(value, f.span(f.tail(body)));
    f.dead = false;
    if f.clash { return f }
    if !f.paths.is_empty() { f.solve() }
    if full { f.solve_loans() }
    f
}

impl Flow<'_, '_, '_> {
    // -------------------------------------------- The graph

    fn label(&mut self) -> u32 {
        self.blocks.push(Block { start: 0, end: 0, to: [NONE; 2], used: false });
        self.blocks.len() as u32 - 1
    }
    fn end(&mut self, to: [u32; 2]) {
        if self.dead { return }
        for t in to { if t != NONE { self.blocks[t as usize].used = true } }
        if let Some(&b) = self.order.last() {
            let b = &mut self.blocks[b as usize];
            (b.end, b.to) = (self.events.len() as u32, to);
        }
        self.dead = true;
    }
    fn jump(&mut self, to: u32) { self.end([to, NONE]) }
    /// Begin a block; what follows is dead if nothing jumps to it.
    fn place(&mut self, label: u32) {
        if !self.blocks[label as usize].used { return }
        self.blocks[label as usize].start = self.events.len() as u32;
        self.order.push(label);
        self.dead = false;
    }
    fn event(&mut self, e: Event) { if !self.dead { self.events.push(e) } }

    // -------------------------------------------- Regions

    /// Has it a region for its references, and one for those in what they lead to?
    fn is_pair(&self, t: Tv) -> bool {
        if self.tt.is_ref(t) { return self.tt.holds(&self.c.vars, self.behind_type(t)) }
        self.tt.get(t).is_some_and(|d| self.tt.parts_of(d).iter().any(|p| self.is_pair(self.c.vars.settle(*p))))
    }
    /// Is it a `&&str`?
    fn is_text_ref(&self, t: Tv) -> bool { self.tt.is_ref(t) && self.behind_type(t) == REF_STR }
    /// Can other references be written through it?
    fn writes(&self, t: Tv) -> bool {
        let Some(d) = self.tt.get(t) else { return false };
        d.kind == crate::types::Kind::RefMut && self.is_pair(t) || self.tt.parts_of(d).iter().any(|p| self.writes(self.c.vars.settle(*p)))
    }
    /// Is it, or is there in it, a `&mut` to a value of several parts with texts in it?
    fn rewrites(&self, t: Tv) -> bool {
        let Some(d) = self.tt.get(t) else { return false };
        d.kind == crate::types::Kind::RefMut && { let to = self.c.vars.settle(d.elem); to != REF_STR && self.tt.holds(&self.c.vars, to) }
            || self.tt.parts_of(d).iter().any(|p| self.rewrites(self.c.vars.settle(*p)))
    }
    /// Such texts must last for ever, as those in a list, so that one can be put there anywhere.
    fn lasting_texts(&mut self, r: u32, t: Tv, at: (u32, u32)) {
        if r != NONE && self.l.pair[r as usize] && self.rewrites(t) { self.l.goal(r + 1, Goal::Kept, at) }
    }
    fn behind_type(&self, t: Tv) -> Tv { if self.tt.is_ref(t) { self.tt.get(t).map_or(t, |d| self.c.vars.settle(d.elem)) } else { t } }
    /// A new region for a value of type `t`, or NONE if that holds no reference.
    fn region(&mut self, t: Tv, owner: u32) -> u32 {
        if !self.tt.holds(&self.c.vars, t) { return NONE }
        let pair = self.is_pair(t);
        self.l.region(owner, pair)
    }
    fn uses(&mut self, r: u32, at: (u32, u32)) { if r != NONE { self.event(Event::Use(r, at)) } }
    /// Everything in one region is also in another, of a value of the type `t`.
    fn flow(&mut self, from: u32, to: u32, t: Tv) {
        if from == NONE || to == NONE { return }
        self.l.flow(from, to);
        if !self.l.pair[to as usize] || !self.is_pair(t) { return }
        // What is further inside has no region of its own.
        let inner = from + self.l.pair[from as usize] as u32;
        self.l.flow(inner, to + 1);
        // Through a `&mut`, something else can be written there.
        if self.writes(t) { self.l.flow(to + 1, inner) }
    }
    /// The value of an expression becomes a part of the result, whose references may borrow
    /// from the parameters in `each`. Only what is put together right there is taken apart.
    fn expect(&mut self, id: u32, each: &[u8]) {
        if each.is_empty() { return }
        let tail = self.tail(id);
        let n = self.node(tail);
        match n.kind {
            K::If => for e in [n.b, n.c] { if e != NONE { self.expect(e, each) } },
            K::Match => for i in 0..n.c { self.expect(self.p.extra[(n.b + 3 * i + 2) as usize], each) },
            K::Tuple | K::Variant if self.tt.references(&self.c.vars, self.c.ty(tail)) == each.len() => {
                let t = self.c.ty(tail);
                let count = |f: &Self, i: u32| f.tt.references(&f.c.vars, f.part_type(t, i));
                let first = if n.kind == K::Tuple { 0 } else { crate::check::first_part(self.tt, t, n.c) };
                let mut from = (0..first).map(|i| count(self, i)).sum();
                for i in 0..n.b {
                    let to = from + count(self, first + i);
                    self.expect(self.p.extra[(n.a + i) as usize], &each[from..to]);
                    from = to;
                }
            }
            _ => { let from = self.common(self.c.ty(id), each); self.due.push((id, from)) }
        }
    }
    /// The parameters from which all references in a value may borrow. Those behind another
    /// reference must last for ever anyway, see `leave`.
    fn common(&self, t: Tv, each: &[u8]) -> u8 {
        if self.tt.is_ref(t) { return each[0] }
        let Some(d) = self.tt.get(t).filter(|d| d.kind.is_compound() && self.tt.references(&self.c.vars, t) == each.len()) else { return each.iter().fold(!0, |a, e| a & e) };
        let mut from = 0;
        self.tt.parts_of(d).iter().fold(!0, |all, p| {
            let p = self.c.vars.settle(*p);
            let to = from + self.tt.references(&self.c.vars, p);
            let part = if to > from { self.common(p, &each[from..to]) } else { !0 };
            from = to;
            all & part
        })
    }
    /// The value of an expression where a `want` is wanted.
    fn given(&mut self, id: u32, want: Tv) -> u32 {
        let r = self.value(id);
        if let Some(i) = self.due.iter().position(|d| d.0 == id) {
            let (_, from) = self.due.swap_remove(i);
            if !self.dead { self.l.goal(r, Goal::Part(from), self.span(self.tail(id))) }
        }
        // `&&str` turns into `&str`.
        if r != NONE && want == REF_STR && self.is_text_ref(self.c.ty(id)) { r + 1 } else { r }
    }
    /// Give the variable or value with the region `to` the value in `from`.
    fn hand_over(&mut self, from: u32, to: u32, t: Tv, at: (u32, u32)) {
        if to != NONE { self.event(Event::Def(to)) }
        self.uses(from, at);
        self.flow(from, to, t);
    }
    /// The value of a branch or `break` becomes that of the whole, in the region `to`.
    fn one_of(&mut self, id: u32, to: u32, t: Tv) {
        let (r, at) = (self.given(id, t), self.span(self.tail(id)));
        self.hand_over(r, to, t, at);
        if r != NONE && to != NONE { self.l.joins.push((to, r, at)) }
    }
    /// A temporary value that can be borrowed.
    fn temporary(&mut self) -> u32 {
        self.temp += 1;
        self.scope.push(self.temp - 1);
        self.temp - 1
    }
    /// Everything in scope from `base` on goes away.
    fn kill(&mut self, base: usize) {
        if !self.full || self.dead { return }
        for i in (base..self.scope.len()).rev() {
            let a = self.l.access(self.scope[i], &[], How::Dead, (0, 0));
            self.event(Event::Check(a));
        }
    }
    fn unwind(&mut self, base: usize) { self.kill(base); self.scope.truncate(base) }
    /// Return from the function.
    fn leave(&mut self, value: u32, at: (u32, u32)) {
        if value != NONE && !self.dead {
            self.l.goal(value, Goal::Return, at);
            // A signature can only say that those further inside last for ever.
            if self.l.pair[value as usize] { self.l.goal(value + 1, Goal::Static, at) }
        }
        self.uses(value, at);
        self.kill(0);
        self.end([NONE; 2]);
    }
    /// The text at `at` goes into a field or element, which only text that lasts for ever may.
    fn stored(&mut self, r: u32, at: (u32, u32)) {
        if r == NONE || self.dead { return }
        for r in r..=r + self.l.pair[r as usize] as u32 { self.l.goal(r, Goal::Kept, at) }
        self.uses(r, at);
    }
    /// An expression whose value goes there.
    fn part(&mut self, id: u32, want: Tv) { let r = self.given(id, want); self.stored(r, self.span(id)) }

    // -------------------------------------------- Places

    fn node(&self, id: u32) -> Node { self.p.nodes[id as usize] }
    fn span(&self, id: u32) -> (u32, u32) { let n = &self.p.nodes[id as usize]; (n.start, n.end) }
    fn text(&self, (s, e): (u32, u32)) -> String { String::from_utf8_lossy(self.p.src(s, e)).into_owned() }
    fn is_place(&self, id: u32) -> bool { matches!(self.node(id).kind, K::Path | K::Field | K::Index | K::Deref) }
    fn is_ref(&self, id: u32) -> bool { self.tt.is_ref(self.c.ty(id)) }
    /// Is it a reference that a method made from its receiver, or the like?
    fn refers(&self, id: u32) -> bool { self.is_ref(id) || self.c.ty(id) == REF_STR && !self.is_place(id) }
    /// Does it name a place, a part of one, or a reference to one?
    fn leads_somewhere(&self, id: u32) -> bool {
        let n = self.node(id);
        match n.kind {
            K::Ref => self.leads_somewhere(n.a),
            K::Method => self.refers(id) && self.leads_somewhere(n.a),
            K::Part => true,
            _ => self.is_place(id),
        }
    }
    /// The expression that gives a block its value.
    fn tail(&self, mut id: u32) -> u32 {
        while let Node { kind: K::Block, c, .. } = self.node(id) && c != NONE { id = c }
        id
    }
    /// Is it a constant, which rustc keeps for ever if it is borrowed?
    fn is_constant(&self, id: u32) -> bool {
        let n = self.node(id);
        match n.kind {
            K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Nothing | K::Unit => true,
            K::Tuple | K::Variant => (n.a..n.a + n.b).all(|i| self.is_constant(self.p.extra[i as usize])),
            K::Neg | K::Not => self.is_constant(n.a),
            K::Array if n.op != VEC => (n.a..n.a + n.b).all(|i| self.is_constant(self.p.extra[i as usize])),
            _ => false,
        }
    }

    /// Work out which place an expression names, evaluating the indexes in it. With
    /// `change`, it is about to be changed. Other expressions are evaluated, and give
    /// a temporary value.
    fn find(&mut self, id: u32, change: bool) -> Place {
        let n = self.node(id);
        match n.kind {
            K::Path => {
                let value = if self.full && n.c != NONE { self.regions[n.c as usize] } else { NONE };
                Place { value, ..Place::new(n.c, vec![]) }
            }
            K::Field => { let mut p = self.behind(n.a, change); p.steps.push(n.b); p.still |= self.behind_type(self.c.ty(n.a)) < DEF; p }
            K::Deref => self.behind(n.a, change),
            K::Index | K::Part => {
                let mut p = self.behind(n.a, change);
                let mut t = self.behind_type(self.c.ty(n.a));
                if n.kind == K::Part && t == REF_STR && self.is_ref(n.a) { (p, t) = (self.text_at(p, self.span(n.a)), STR) }
                if p.called.is_none() && (n.kind == K::Part || self.tt.kind(t) == Some(crate::types::Kind::Vec)) { p.called = Some(p.steps.len() as u32) }
                // Only the whole of a constant lasts for ever.
                if self.full && !self.dead && p.root == NONE && p.via == NONE && !p.shared { p.root = self.temporary() }
                // Calls of `Index` get the value before the index, the others after it.
                let early = p.called == Some(p.steps.len() as u32);
                if early { self.need(&p, self.span(n.a)) }
                let base = self.borrows.len();
                self.hold(&p, n, change);
                for i in if n.kind == K::Part { [n.b, n.c] } else { [n.b, NONE] } { if i != NONE { self.value(i); } }
                self.release(base, NONE, (n.start, n.end));
                // Even `let _ = a[0];` looks at `a`.
                if !early { self.need(&p, self.span(n.a)) }
                p.steps.push(INDEX);
                p.still = true;
                p
            }
            K::Ref if !self.full => {
                let mutable = n.op & PASS_MUT != 0;
                let mut p = self.find(n.a, mutable);
                if mutable { self.writable(&p, self.span(id)) }
                (p.exclusive, p.frozen) = (p.exclusive || mutable, !mutable);
                p
            }
            // `s.trim()` and others that give a part of their receiver.
            K::Method if !self.full && self.refers(id) => { let mut p = self.behind(n.a, false); p.steps.push(INDEX); p.frozen = true; p }
            _ => {
                let value = self.value(id);
                let root = if !self.full || self.dead || !change && self.is_constant(id) { NONE } else { self.temporary() };
                Place { value, ..Place::new(root, vec![]) }
            }
        }
    }
    /// In `a[i][j]`, evaluating `j` must not change what `a[i]` is. `n` is an Index or Part
    /// of `p`.
    fn hold(&mut self, p: &Place, n: Node, change: bool) {
        let simple = |i: u32| i == NONE || matches!(self.node(i).kind, K::Lit | K::Const | K::Path);
        let simple = simple(n.b) && (n.kind != K::Part || simple(n.c));
        if p.called.is_none() && !p.steps.contains(&INDEX) { return }
        let kind = if p.called.is_some() && (change || p.exclusive) { Kind::Mut } else { Kind::Shared };
        let at = self.span(n.a);
        self.access(if kind == Kind::Mut { Access::Borrow } else { Access::Read }, p, at);
        if self.full && simple { return }
        let mut region = NONE;
        if self.full {
            region = self.l.region(NONE, false);
            self.lend(p, kind, at, region);
        }
        // Nor may the reference be made to lead elsewhere.
        if self.full && p.called.is_none() && p.root != NONE && p.steps.contains(&DEREF) {
            self.lend(&Place::new(p.root, vec![]), Kind::Shared, at, region);
        }
        let place = Place { called: p.called, ..Place::new(p.root, p.steps.clone()) };
        self.borrows.push(Borrow { place, kind, region, loan: NONE });
    }
    /// The same, or what it refers to if it is a reference.
    fn behind(&mut self, id: u32, change: bool) -> Place {
        let t = self.c.ty(id);
        if t == REF_STR {
            let via = self.value(id);
            // Without the loans, what a literal refers to belongs to nobody.
            return Place { via, shared: true, ..Place::new(NONE, if self.full { vec![DEREF] } else { vec![] }) };
        }
        let is_ref = self.tt.is_ref(t);
        let shared = self.tt.kind(t) == Some(crate::types::Kind::Ref);
        if self.full && is_ref && !self.is_place(id) {
            let via = self.value(id);
            return Place { via, shared, frozen: shared, exclusive: !shared, ..Place::new(NONE, vec![DEREF]) };
        }
        let mut p = self.find(id, change);
        if is_ref && self.is_place(id) {
            p.via = self.held(&p, t);
            p.steps.push(DEREF);
            p.shared |= shared;
        }
        p
    }
    /// The text that the `&str` at a place leads to.
    fn text_at(&mut self, p: Place, at: (u32, u32)) -> Place {
        if !self.full { return Place::new(NONE, vec![]) }
        let via = self.copy(&p, REF_STR, at);
        Place { via, shared: true, ..Place::new(NONE, vec![DEREF]) }
    }
    /// The region of the value of type `t` at a place, or NONE if that lasts for ever.
    fn held(&self, p: &Place, t: Tv) -> u32 {
        if p.still || !self.tt.holds(&self.c.vars, t) { return NONE }
        if !p.steps.contains(&DEREF) { return p.value }
        if p.via != NONE && self.l.pair[p.via as usize] { p.via + 1 } else { p.via }
    }
    /// Use what leads to a place.
    fn touch(&mut self, p: &Place, at: (u32, u32)) {
        if !self.full { return }
        self.uses(p.via, at);
        if !p.steps.contains(&DEREF) { self.uses(p.value, at) }
    }
    /// Copy the value at a place.
    fn copy(&mut self, p: &Place, t: Tv, at: (u32, u32)) -> u32 {
        self.access(Access::Read, p, at);
        self.need(p, at);
        if !self.full || self.dead { return NONE }
        let r = self.region(t, NONE);
        if r != NONE {
            self.event(Event::Def(r));
            self.flow(self.held(p, t), r, t);
        }
        self.touch(p, at);
        r
    }

    /// The path for a place, or for the array that it is in. The flag says
    /// whether it is exactly the place.
    fn path(&mut self, p: &Place) -> Option<(u32, bool)> {
        if p.root == NONE { return None }
        let mut at = self.path_of.get(p.root as usize).copied().unwrap_or(NONE);
        if at == NONE { return None }
        for &s in &p.steps {
            if s >= DEREF { return Some((at, false)) }
            let mut child = self.paths[at as usize].first;
            while child != NONE && self.paths[child as usize].field != s { child = self.paths[child as usize].next }
            if child == NONE {
                child = self.paths.len() as u32;
                let next = std::mem::replace(&mut self.paths[at as usize].first, child);
                self.paths.push(Path { decl: p.root, field: s, first: NONE, next });
            }
            at = child;
        }
        Some((at, true))
    }

    /// Require the place to have a value.
    fn need(&mut self, p: &Place, at: (u32, u32)) {
        if self.dead { return }
        if let Some((path, _)) = self.path(p) { self.events.push(Event::Need(path, at)) }
    }

    /// Note a use of a place, or check it against the borrows on the stack.
    fn access(&mut self, how: Access, p: &Place, at: (u32, u32)) {
        if !self.full {
            self.clash |= !self.dead && self.borrows.iter().any(|b| (how != Access::Read || b.kind == Kind::Mut) && overlap(&b.place, p));
            return;
        }
        self.note(match how { Access::Read => How::Read, Access::Write => How::Write, Access::Borrow => How::Take, Access::Move => How::Move }, p, at);
    }
    fn note(&mut self, how: How, p: &Place, at: (u32, u32)) {
        if self.dead || p.root == NONE { return }
        let a = self.l.access(p.root, &p.steps, how, at);
        self.events.push(Event::Check(a));
    }

    /// Require that the place may be changed.
    fn writable(&mut self, p: &Place, at: (u32, u32)) {
        if self.dead { return }
        if self.guarded.contains(&p.root) {
            let m = "what a pattern binds can only be looked at in the condition after it; change it in the arm itself";
            return self.diags.push(diag("changed-in-guard", at.0, at.1, m.into()));
        }
        if p.frozen {
            let m = "this cannot be changed through a `&`; leave out the `&`, or write `&mut`";
            return self.diags.push(diag("immutable-reference", at.0, at.1, m.into()));
        }
        if p.exclusive || p.root as usize >= self.c.decls.len() { return }
        let d = self.c.decls[p.root as usize];
        // Through a `&mut` anything can be changed, but not if there is a `&` on the way.
        let (mut through, mut shared, mut t) = (false, false, self.c.vars.settle(d.ty));
        for &s in &p.steps {
            if s != DEREF { t = if s == INDEX { self.tt.get(t).map_or(ERR, |d| self.c.vars.settle(d.elem)) } else { self.part_type(t, s) }; continue }
            (through, shared) = (true, shared || self.tt.kind(t) != Some(crate::types::Kind::RefMut));
            t = self.behind_type(t);
        }
        if through && !shared { return }
        if !through && d.mutable || self.told.contains(&p.root) { return }
        self.told.push(p.root);
        let name = self.text((d.start, d.end));
        self.diags.push(if !through {
            let fix = insert(d.start, "mut ", "declare it `mut`");
            let m = format!("`{name}` is changed here, but is not declared `mut`");
            diag_fix("missing-mut", at.0, at.1, m, Some(fix))
        } else {
            let fix = (name == "self").then(|| insert(d.start, "mut ", "take `&mut self`"));
            let m = format!("`{name}` is a `&` reference, so what it refers to cannot be changed; it must be `&mut`");
            diag_fix("immutable-reference", at.0, at.1, m, fix)
        });
    }

    /// Give the place, of type `t`, a value whose region is `value`.
    fn assign(&mut self, p: &Place, at: (u32, u32), value: u32, t: Tv) {
        if self.dead { return }
        self.access(Access::Write, p, at);
        if self.full {
            match p.steps.last() {
                None => {
                    self.hand_over(value, p.value, t, at);
                    if value != NONE && self.is_param(p.root) { self.l.goal(value, Goal::Param(p.root), at) }
                }
                _ => self.put(p, at, value, t),
            }
            self.uses(p.via, at);
        }
        let path = self.path(p);
        let late = p.steps.is_empty() && self.c.decls.get(p.root as usize).is_some_and(|d| !d.init);
        match path {
            // The only value that an immutable variable gets may come late.
            Some((path, _)) if late && !self.c.decls[p.root as usize].mutable => self.events.push(Event::Once(path, at)),
            _ => self.writable(p, at),
        }
        let Some((path, exact)) = path else { return };
        if !exact { return self.events.push(Event::Need(path, at)) }
        if !p.steps.is_empty() { self.events.push(Event::NeedAround(path, at)) }
        self.events.push(Event::Set(path));
    }
    /// Put a value with the region `value` where others may be too: into a part of a tuple, or
    /// what a `&mut &str` leads to.
    fn put(&mut self, p: &Place, at: (u32, u32), value: u32, t: Tv) {
        if p.still { return self.stored(value, at) }
        let held = self.held(p, t);
        self.flow(value, held, t);
        if value != NONE && held != NONE { self.l.joins.push((held, value, at)) }
        self.uses(value, at);
        if value != NONE && self.is_param(p.root) && !p.steps.contains(&DEREF) { self.l.goal(value, Goal::Param(p.root), at) }
    }
    fn is_param(&self, d: u32) -> bool { d < self.c.decls.len() as u32 && self.l.is_param(d) }

    // -------------------------------------------- Expressions

    /// Evaluate an expression for its value, which copies or moves a place. Gives its
    /// region, or NONE if it holds no reference, or one that lasts for ever.
    fn value(&mut self, id: u32) -> u32 {
        if self.dead { return NONE }
        let n = self.node(id);
        let at = (n.start, n.end);
        match n.kind {
            K::Path if self.full && n.op & PASS_ON != 0 => {
                let kind = if n.op & PASS_MUT != 0 { Kind::Mut } else { Kind::Shared };
                return self.pass_on(id, kind);
            }
            K::Path | K::Field | K::Index | K::Deref | K::Part => {
                let p = self.find(id, false);
                if p.exclusive && !self.full { self.access(Access::Borrow, &p, at) }
                return self.take(&p, id);
            }
            K::Try => return self.attempt(id, n),
            K::Match => return self.match_expr(id, n),
            K::Tuple | K::Variant => return self.made(id, n),
            // Only as a condition.
            K::Is | K::Nothing => {}
            K::Err | K::Unit | K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Long => {}
            // What `get` is given.
            K::Range => for e in [n.a, n.b] { if e != NONE { self.value(e); } },
            K::Ref if self.full => return self.reference(id, n),
            K::Ref if self.leads_somewhere(n.a) => {
                let base = self.borrows.len();
                let place = self.find(id, false);
                self.borrow(place, Kind::Shared, at);
                self.borrows.truncate(base);
            }
            K::Ref => { self.value(n.a); }
            K::Not | K::Neg | K::Cast => { let r = self.value(n.a); self.uses(r, at) }
            K::Repeat => { self.part(n.a, self.elem(id)); if n.op == VEC { self.value(n.b); } }
            K::Make if n.op == make::TEXT => self.look_at(&[n.a], at),
            K::Make => if n.a != NONE { self.value(n.a); },
            K::Exit => { self.value(n.a); self.end([NONE; 2]) }
            K::Raw => for i in n.b..n.b + n.c { self.value(self.p.extra[i as usize]); },
            K::Bin => {
                let mut spine = vec![];
                let mut left = id;
                while self.node(left).kind == K::Bin { spine.push(left); left = self.node(left).a }
                // Comparing references borrows them.
                if n.op >= CMP && self.is_ref(n.a) { self.look_at(&[n.a, n.b], at); return NONE }
                let mut l = self.value(left);
                for m in spine.into_iter().rev() {
                    let r = self.value(self.node(m).b);
                    self.uses(std::mem::replace(&mut l, NONE), at);
                    self.uses(r, at);
                }
            }
            K::Concat => {
                let mut spine = vec![];
                let mut left = id;
                while self.node(left).kind == K::Concat { spine.push(left); left = self.node(left).a }
                self.value(left);
                for m in spine.into_iter().rev() { self.look_at(&[self.node(m).b], at) }
            }
            K::Same => self.look_at(&[n.a, n.b], at),
            K::AssertCmp => {
                let base = self.borrows.len();
                self.look_on(&[n.a, n.b]);
                self.use_from(base, at);
                self.unless(n.c, base, at);
                self.borrows.truncate(base);
            }
            K::Print => {
                let args = n.a as usize..(n.a + n.b) as usize;
                let p = self.p;
                self.look_at(&p.extra[args], at);
                if n.op == print::PANIC { self.end([NONE; 2]) }
            }
            K::And | K::Or => {
                let join = self.label();
                self.condition(id, join, join);
                self.place(join);
            }
            K::Struct => {
                let t = self.c.ty(id);
                for i in 0..n.b {
                    let at = n.a as usize + NAME + i as usize * 4;
                    let (field, value) = (self.p.extra[at + 2], self.p.extra[at + 3]);
                    let want = self.tt.as_struct(t).and_then(|s| self.tt.fields_of(s).get(field as usize)).map_or(ERR, |f| f.ty);
                    self.part(value, want);
                }
            }
            K::Array => { let t = self.elem(id); for i in n.a..n.a + n.b { self.part(self.p.extra[i as usize], t) } }
            K::Call => {
                let base = self.borrows.len();
                return self.arguments(id, n, base);
            }
            K::Method => return self.method(id, n),
            K::Assign => {
                let t = self.c.ty(n.a);
                let r = self.given(n.b, t);
                let p = self.find(n.a, true);
                if self.c.tys[n.a as usize] != ERR { self.assign(&p, at, r, t) }
            }
            K::AssignOp if self.c.ty(n.a) == STRING => {
                let base = self.borrows.len();
                let place = self.find(n.a, true);
                self.borrow(place, Kind::Waiting, self.span(n.a));
                self.look_on(&[n.b]);
                self.release(base, NONE, at);
            }
            K::AssignOp => {
                let r = self.value(n.b);
                let p = self.find(n.a, true);
                self.need(&p, self.span(n.a));
                self.uses(r, at);
                if self.c.tys[n.a as usize] != ERR { self.assign(&p, at, NONE, UNIT) }
            }
            K::Block => {
                let outer = self.scope.len();
                for i in n.a..n.a + n.b {
                    let s = self.p.extra[i as usize];
                    let base = self.scope.len();
                    match self.node(s).kind { K::Let => self.let_stmt(s), K::Bind => self.unpack(s), _ => { self.value(s); self.unwind(base) } }
                }
                let r = if n.c != NONE { self.value(n.c) } else { NONE };
                self.unwind(outer);
                return r;
            }
            K::Let | K::Bind => {}
            K::If => return self.if_expr(id, n),
            K::While => {
                let (head, body, exit) = (self.label(), self.label(), self.label());
                self.jump(head);
                self.place(head);
                let base = self.scope.len();
                let no = self.label();
                self.condition(n.a, body, no);
                self.place(no);
                self.kill(base);
                self.jump(exit);
                self.place(body);
                self.turn(n.b, Turn { head, exit, scope: base, value: NONE, ty: UNIT });
            }
            K::Loop => {
                let (head, exit) = (self.label(), self.label());
                let value = if self.full { self.region(self.c.ty(id), NONE) } else { NONE };
                self.jump(head);
                self.place(head);
                self.turn(n.a, Turn { head, exit, scope: self.scope.len(), value, ty: self.c.ty(id) });
                if !self.dead { return value }
            }
            K::For => self.for_loop(n),
            K::Break | K::Continue | K::Return => self.go(id, n),
            K::Assert => {
                let (ok, bad) = (self.label(), self.label());
                self.condition(n.a, ok, bad);
                self.place(bad);
                if n.b != NONE { let base = self.scope.len(); self.value(n.b); self.scope.truncate(base) }
                self.end([NONE; 2]);
                self.place(ok);
            }
            K::Panic => self.end([NONE; 2]),
        }
        NONE
    }
    /// The type of the elements of an array or vector.
    fn elem(&self, id: u32) -> Tv { self.tt.get(self.c.ty(id)).map_or(ERR, |d| self.c.vars.settle(d.elem)) }

    /// `&x`, whose value is kept.
    fn reference(&mut self, id: u32, n: Node) -> u32 {
        let kind = if n.op & PASS_MUT != 0 { Kind::Mut } else { Kind::Shared };
        let at = (n.start, n.end);
        let p = self.find(n.a, kind == Kind::Mut);
        if n.op & LASTS != 0 && p.root != NONE && let Some(i) = self.scope.iter().position(|r| *r == p.root) && p.root as usize >= self.c.decls.len() {
            self.lasting.push(self.scope.remove(i));
        }
        let r = self.region(self.c.ty(id), NONE);
        if r == NONE { return NONE }
        self.need(&p, at);
        // Nothing is kept anywhere for `&[]`, so that may even be returned.
        if let Node { kind: K::Array, b: 0, op, .. } = self.node(n.a) && op != VEC { self.event(Event::Def(r)); return r }
        if kind == Kind::Mut { self.writable(&p, at) }
        self.access(if kind == Kind::Mut { Access::Borrow } else { Access::Read }, &p, at);
        self.lend(&p, kind, at, r);
        self.lasting_texts(r, self.c.ty(id), at);
        r
    }
    /// Note a loan of a place, for the region `r`. Gives its number, or NONE if there is
    /// nothing to look after.
    fn lend(&mut self, p: &Place, kind: Kind, at: (u32, u32), r: u32) -> u32 {
        if self.dead { return NONE }
        self.event(Event::Def(r));
        self.l.flow(p.via, r);
        self.inner_loans(p, kind != Kind::Shared, at, r);
        let mut loan = NONE;
        if p.root != NONE && !p.shared {
            loan = self.l.loan(r, p, kind, at);
            self.event(Event::Issue(loan));
        }
        if p.root == NONE && p.via == NONE && !p.shared { self.l.frame(r) }
        self.touch(p, at);
        loan
    }
    /// The region `r` is of a reference to a place, or to something in it. If there are
    /// references in that too, they are in the region after it.
    fn inner_loans(&mut self, p: &Place, change: bool, at: (u32, u32), r: u32) {
        if !self.l.pair[r as usize] { return }
        let text = self.held(p, REF_STR);
        self.l.flow(text, r + 1);
        if text != NONE && self.l.pair[text as usize] { self.l.flow(text + 1, r + 1) }
        if change { if text != NONE { self.l.flow(r + 1, text) } else { self.l.goal(r + 1, Goal::Kept, at) } }
    }
    /// Pass on a reference that is a variable: borrow what it leads to again.
    fn pass_on(&mut self, id: u32, kind: Kind) -> u32 {
        let at = self.span(id);
        let place = self.behind(id, false);
        let base = self.borrows.len();
        self.borrow(place, kind, at);
        self.borrows.drain(base..).next().map_or(NONE, |b| b.region)
    }

    /// `break`, `continue` or `return`.
    fn go(&mut self, id: u32, n: Node) {
        let at = self.span(if n.a != NONE && n.kind != K::Continue { n.a } else { id });
        if n.kind == K::Return {
            if n.a != NONE && self.full { self.expect(n.a, &self.c.each) }
            let r = if n.a != NONE { self.given(n.a, REF_STR) } else { NONE };
            return self.leave(r, at);
        }
        let Some(&Turn { head, exit, scope, value, ty }) = self.loops.last() else { return self.end([NONE; 2]) };
        if n.kind == K::Break && n.a != NONE {
            self.one_of(n.a, value, ty);
        }
        self.kill(scope);
        self.jump(if n.kind == K::Break { exit } else { head });
    }

    /// A message, which is evaluated only if an assertion fails. What was compared is
    /// on the stack from `base` on, and is told too.
    fn unless(&mut self, message: u32, base: usize, at: (u32, u32)) {
        if message == NONE { return }
        let (ok, bad) = (self.label(), self.label());
        self.end([ok, bad]);
        self.place(bad);
        let scope = self.scope.len();
        // The panic, which ends the block, prints what was looked at as well.
        let (n, p) = (self.node(message), self.p);
        self.look_at(&p.extra[n.a as usize..(n.a + n.b) as usize], self.span(message));
        self.scope.truncate(scope);
        self.use_from(base, at);
        self.end([NONE; 2]);
        self.place(ok);
    }

    fn for_loop(&mut self, n: Node) {
        let base = self.borrows.len();
        let at = n.a as usize;
        let mut over = None;
        if n.op == range::OTHER {
            over = self.c.heads.get(self.p.extra[at + 3] as usize).copied();
            if let Some(h) = over { self.head(h) }
        } else {
            self.value(n.b);
            self.value(self.p.extra[at + 3]);
        }
        let (head, body, exit) = (self.label(), self.label(), self.label());
        self.jump(head);
        self.place(head);
        // Every turn gives the variables a new value.
        let named = [n.flags & WILD == 0, self.p.extra[at + 4] != NONE && self.p.extra[at + 7] & FIRST_WILD == 0];
        let decls = [(2, named[0]), (6, named[1])].map(|(i, named)| if named { self.p.extra[at + i] } else { NONE });
        if let Some(h) = over && decls[0] != NONE && self.full && !self.dead {
            let (r, t) = (self.regions[decls[0] as usize], self.c.vars.settle(self.c.decls[decls[0] as usize].ty));
            if r != NONE {
                self.event(Event::Def(r));
                let parts = matches!(h.over, Over::Split(_) | Over::Words | Over::Lines);
                if (parts || self.tt.is_ref(t)) && let Some(b) = self.borrows.get(base) { self.l.flow(b.region, r) }
                if self.is_pair(t) && self.tt.kind(t) == Some(crate::types::Kind::RefMut) { self.l.goal(r + 1, Goal::Kept, self.span(h.of)) }
            }
        }
        if let Some(h) = over { self.use_from(base, self.span(h.of)) }
        self.end([body, exit]);
        self.place(body);
        let scope = self.scope.len();
        for d in decls {
            if d == NONE { continue }
            if self.path_of[d as usize] != NONE { self.event(Event::Set(self.path_of[d as usize])) }
            if self.full { self.scope.push(d) }
        }
        self.turn(n.c, Turn { head, exit, scope, value: NONE, ty: UNIT });
        self.borrows.truncate(base);
    }
    /// What a loop goes over is evaluated, and stays borrowed for the whole loop. The first
    /// on the stack is what the items come from.
    fn head(&mut self, h: crate::check::Head) {
        let at = self.span(h.of);
        let base = self.borrows.len();
        match h.over {
            Over::Range => { let r = self.node(h.of); self.value(r.a); self.value(r.b); }
            Over::Elements(By::Value) => { self.value(h.of); }
            Over::Elements(by) if self.full => {
                let place = self.behind(h.of, by == By::RefMut);
                let root = place.root;
                self.borrow(place, if by == By::RefMut { Kind::Mut } else { Kind::Shared }, at);
                // The variable itself is used up, but not what it refers to.
                if h.taken && let Some((path, true)) = self.path(&Place::new(root, vec![])) {
                    self.event(Event::Move(path));
                    self.moves.push((root, at, false));
                }
            }
            Over::Elements(By::RefMut) if self.leads_somewhere(h.of) => {
                let place = self.behind(h.of, true);
                self.borrow(place, Kind::Mut, at);
            }
            _ => self.go_over(h.of),
        }
        for b in &self.borrows[base..] { if b.region != NONE { self.l.owned_by(b.region, LOOP) } }
        if let Over::Split(pattern) = h.over { self.go_over(pattern) }
        if h.step != NONE { self.value(h.step); }
    }

    /// Something that a loop looks at: a copy, or the thing itself.
    fn go_over(&mut self, id: u32) {
        let t = self.c.ty(id);
        if self.full && t != CHAR {
            let mut place = self.behind(id, false);
            if self.is_text_ref(t) { place = self.text_at(place, self.span(id)) }
            self.borrow(place, Kind::Shared, self.span(id));
        } else if t == CHAR || t == REF_STR && self.is_place(id) { self.value(id); } else { self.look_on(&[id]) }
    }

    /// The body of a loop, then what follows the loop.
    fn turn(&mut self, body: u32, turn: Turn) {
        let Turn { head, exit, scope, .. } = turn;
        self.loops.push(turn);
        self.value(body);
        self.loops.pop();
        self.unwind(scope);
        self.jump(head);
        self.place(exit);
    }

    /// Copy a value out of a place, or move it if its type is not Copy.
    fn take(&mut self, p: &Place, id: u32) -> u32 {
        if self.dead { return NONE }
        self.take_at(p, self.c.ty(id), self.span(id), self.node(id).kind != K::Deref)
    }
    /// The same for a value of type `t`. `fix`: `.clone()` can be written after it.
    fn take_at(&mut self, p: &Place, t: Tv, at: (u32, u32), fix: bool) -> u32 {
        if self.tt.is_copy(&self.c.vars, t) { return self.copy(p, t, at) }
        let shown = || format!("`{}` does not derive `Copy`", self.tt.show(&self.c.vars, t));
        if let Some(s) = p.steps.iter().copied().find(|&s| s >= DEREF).or((p.exclusive || p.frozen).then_some(DEREF)) {
            let (code, from) = if s == DEREF { ("move-out-of-reference", "a reference") } else { ("move-out-of-array", "an array or vector") };
            let m = format!("this would move a value out of {from}, because {}; borrow it with `&`, or use `.clone()`", shown());
            let fix = (fix && self.tt.is_clone(&self.c.vars, t)).then(|| insert(at.1, ".clone()", "make a value of its own"));
            self.diags.push(diag_fix(code, at.0, at.1, m, fix));
            return NONE;
        }
        if self.guarded.contains(&p.root) {
            let m = "what a pattern binds can only be looked at in the condition after it, not moved; borrow it with `&`, or use `.clone()`";
            self.diags.push(diag("move-in-guard", at.0, at.1, m.into()));
            return NONE;
        }
        self.access(Access::Move, p, at);
        self.need(p, at);
        if let Some((path, _)) = self.path(p) {
            self.events.push(Event::Move(path));
            self.moves.push((p.root, at, self.tt.is_clone(&self.c.vars, t)));
        }
        if !self.full { return NONE }
        let r = self.region(t, NONE);
        if r != NONE { self.hand_over(self.held(p, t), r, t, at) }
        r
    }

    /// Operands that are only borrowed, all of them until the last is evaluated.
    fn look_at(&mut self, ids: &[u32], at: (u32, u32)) {
        let base = self.borrows.len();
        self.look_on(ids);
        self.release(base, NONE, at);
    }
    /// The same, but the borrows stay.
    fn look_on(&mut self, ids: &[u32]) {
        for &id in ids {
            let at = self.span(id);
            if self.full {
                let region = if self.is_place(id) || self.node(id).kind == K::Part {
                    let place = self.find(id, false);
                    let r = self.l.region(NONE, false);
                    self.need(&place, at);
                    self.access(Access::Read, &place, at);
                    self.lend(&place, Kind::Shared, at, r);
                    // What is there may itself be a reference.
                    let value = self.held(&place, self.c.ty(id));
                    self.l.flow(value, r);
                    if value != NONE && self.l.pair[value as usize] { self.l.flow(value + 1, r) }
                    r
                } else { self.value(id) };
                self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region, loan: NONE });
                continue;
            }
            if !self.leads_somewhere(id) { self.value(id); continue }
            let place = self.find(id, false);
            self.borrow(place, Kind::Shared, at);
        }
    }

    fn borrow(&mut self, place: Place, kind: Kind, at: (u32, u32)) {
        let look = kind == Kind::Shared;
        let kind = match kind { Kind::Waiting if place.called.is_some() => Kind::Mut, Kind::Shared if place.exclusive && !self.full => Kind::Mut, k => k };
        self.need(&place, at);
        // What is only looked at through a `&mut` in it has been checked there.
        if !look { self.writable(&place, at) }
        let (mut region, mut loan) = (NONE, NONE);
        if self.full {
            self.note(match kind { Kind::Shared => How::Read, Kind::Waiting => How::Reserve, Kind::Mut => How::Take }, &place, at);
            region = self.l.region(NONE, false);
            loan = self.lend(&place, kind, at, region);
        } else {
            self.access(if kind == Kind::Shared { Access::Read } else { Access::Borrow }, &place, at);
        }
        self.borrows.push(Borrow { place, kind, region, loan });
    }

    fn method(&mut self, id: u32, n: Node) -> u32 {
        if n.op < method::BY_VALUE && self.tt.is_compound(self.behind_type(self.c.ty(n.a))) { return self.holder_method(id, n) }
        let base = self.borrows.len();
        let at = self.span(n.a);
        let takes = if n.op < method::BY_VALUE { METHODS[n.op as usize].takes } else {
            match n.op { method::BY_REF => Takes::Look, method::BY_MUT => Takes::Change, _ => Takes::Value }
        };
        match takes {
            Takes::Look => {
                let mut place = self.behind(n.a, false);
                let pair = self.is_text_ref(self.c.ty(n.a));
                if self.full && n.op == method::CLONE && (pair || self.c.ty(n.a) == REF_STR) {
                    // A copy of the `&str`.
                    if pair { return self.copy(&place, REF_STR, at) }
                    return place.via;
                }
                if pair { place = self.text_at(place, at) }
                self.borrow(place, Kind::Shared, at);
            }
            Takes::Change => {
                let place = self.behind(n.a, true);
                let kind = if place.exclusive { Kind::Mut } else { Kind::Waiting };
                self.borrow(place, kind, at);
            }
            Takes::ChangeSlice => {
                let slice = self.is_ref(n.a) && self.tt.kind(self.behind_type(self.c.ty(n.a))) == Some(crate::types::Kind::Slice);
                let place = self.behind(n.a, true);
                let kind = if slice && !place.exclusive { Kind::Waiting } else { Kind::Mut };
                self.borrow(place, kind, at);
            }
            Takes::Value if self.is_ref(n.a) => {
                let place = self.behind(n.a, false);
                if self.tt.is_copy(&self.c.vars, self.behind_type(self.c.ty(n.a))) {
                    self.copy(&place, UNIT, at);
                } else {
                    let m = "this method takes `self` by value, which would move it out of a reference";
                    self.diags.push(diag("move-out-of-reference", at.0, at.1, m.into()));
                }
                self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region: NONE, loan: NONE });
            }
            Takes::Value => {
                self.value(n.a);
                self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region: NONE, loan: NONE });
            }
        }
        self.arguments(id, n, base)
    }

    /// The function of the program that a Call or Method calls.
    fn callee(&self, n: Node) -> Option<&FnSig> {
        let sym = match n.kind { K::Call => n.a, _ if n.op >= method::BY_VALUE => self.p.extra[n.b as usize - 1], _ => return None };
        match self.tt.sigs.signature(SymId(sym)) { Some(Sig::Fn(f)) => Some(f), _ => None }
    }

    /// Does the callee want a `&str` as argument number `k`, and must that last for ever?
    fn wants(&self, n: Node, k: usize) -> (bool, Option<Goal>) {
        if let Some(f) = self.callee(n) {
            return match f.params.get(k + (n.kind == K::Method) as usize) {
                Some(Type::StaticStr) => (true, Some(Goal::Static)),
                Some(Type::Ref(t)) => (**t == Type::Str, None),
                Some(t) if t.has_static() => (false, Some(Goal::Static)),
                _ => (false, None),
            };
        }
        let arg = METHODS.get(n.op as usize).filter(|_| n.kind == K::Method).and_then(|m| m.args.get(k));
        match arg {
            Some(method::Arg::Text) => (true, None),
            // For `v.push(text)`
            Some(method::Arg::Elem | method::Arg::Same) => (true, Some(Goal::Kept)),
            _ => (false, None),
        }
    }

    /// The arguments of a call, and the call. Borrows from `base` on are for it.
    fn arguments(&mut self, id: u32, n: Node, base: usize) -> u32 {
        for i in n.b..n.b + n.c {
            let a = self.p.extra[i as usize];
            let arg = self.node(a);
            let at = (arg.start, arg.end);
            if arg.kind == K::Path && arg.op & PASS_ON != 0 {
                let place = if self.full { self.behind(a, false) } else { Place::new(arg.c, vec![DEREF]) };
                let list = self.tt.kind(self.behind_type(self.c.ty(a)));
                let kind = match arg.op & (PASS_MUT | PASS_SLICE) {
                    // rustc does not wait here when an array or vector turns into a slice.
                    k if k == PASS_MUT | PASS_SLICE && list != Some(crate::types::Kind::Slice) => Kind::Mut,
                    k if k & PASS_MUT != 0 => Kind::Waiting,
                    _ => Kind::Shared,
                };
                self.borrow(place, kind, at);
            } else if self.full {
                let (text, goal) = self.wants(n, (i - n.b) as usize);
                let region = self.given(a, if text { REF_STR } else { ERR });
                if region != NONE && !self.dead {
                    if let Some(goal) = goal { self.l.goal(region, goal, at) }
                    // A signature can only say that those further inside last for ever.
                    if self.l.pair[region as usize] && self.callee(n).is_some() { self.l.goal(region + 1, Goal::Static, at) }
                }
                self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region, loan: NONE });
            } else if self.refers(a) && self.leads_somewhere(a) {
                let place = self.find(a, false);
                self.borrow(place, Kind::Shared, at);
            } else {
                self.value(a);
            }
        }
        let mut result = NONE;
        if self.full && !self.dead {
            let gives = if n.kind == K::Method && n.op < method::BY_VALUE { METHODS[n.op as usize].gives } else { Gives::Unit };
            let from = match self.callee(n) {
                Some(f) => f.from,
                None => matches!(gives, Gives::Text | Gives::Slice | Gives::Bytes | Gives::SomePart | Gives::SomePartMut | Gives::SomeText | Gives::SomePair) as u8,
            };
            if from != 0 { result = self.region(self.c.ty(id), NONE) }
            // A `&mut` to an element that is itself a text, which must last for ever.
            if gives == Gives::SomePartMut && result != NONE && self.l.pair[result as usize] { self.l.goal(result + 1, Goal::Kept, self.span(id)) }
            if result != NONE {
                for i in 0..self.borrows.len() - base { if from >> i & 1 != 0 { self.l.flow(self.borrows[base + i].region, result) } }
                self.tell_apart(id, n, base, result);
                self.lasting_texts(result, self.c.ty(id), self.span(id));
            }
        }
        self.release(base, result, self.span(id));
        result
    }

    /// A `Result` whose value and error borrow from different arguments. That is known only
    /// where it is called, for a `?`.
    fn tell_apart(&mut self, id: u32, n: Node, base: usize, result: u32) {
        let each = self.callee(n).map_or(&[][..], |f| &f.each);
        let &[value, error] = self.tt.parts(self.c.ty(id), crate::types::Kind::Result) else { return };
        let count = self.tt.references(&self.c.vars, self.c.vars.settle(value));
        if count + self.tt.references(&self.c.vars, self.c.vars.settle(error)) != each.len() || self.l.pair[result as usize] { return }
        let both = [&each[..count], &each[count..]].map(|e| e.iter().fold(0, |a, e| a | e)).map(|from| {
            if from == 0 { return NONE }
            let r = self.l.region(NONE, false);
            for (i, b) in self.borrows[base..].iter().enumerate() { if from >> i & 1 != 0 { self.l.flow(b.region, r) } }
            self.event(Event::Def(r));
            r
        });
        self.halves = Some((result, both));
    }

    /// A call begins, and with it the borrows from `base` on that waited for that. Then
    /// they end, but for what is in the result.
    fn release(&mut self, base: usize, result: u32, at: (u32, u32)) {
        if self.full {
            for i in base..self.borrows.len() { if self.borrows[i].kind == Kind::Waiting && self.borrows[i].loan != NONE { self.event(Event::Start(self.borrows[i].loan)) } }
            if result != NONE { self.event(Event::Def(result)) }
            self.use_from(base, at);
        } else if !self.dead {
            for (i, b) in self.borrows.iter().enumerate().skip(base).filter(|b| b.1.kind == Kind::Waiting) {
                self.clash |= self.borrows[i + 1..].iter().any(|o| overlap(&b.place, &o.place));
            }
        }
        self.borrows.truncate(base);
    }
    fn use_from(&mut self, base: usize, at: (u32, u32)) { for i in base..self.borrows.len() { self.uses(self.borrows[i].region, at) } }

    fn let_stmt(&mut self, id: u32) {
        let n = self.node(id);
        let base = self.scope.len();
        let outer = std::mem::take(&mut self.lasting);
        if n.flags & WILD != 0 {
            // `_` takes nothing, so a place is not even looked at.
            if n.op == NO_TY && self.is_place(n.b) { self.find(n.b, false); } else { self.value(n.b); }
            self.keep_lasting(base, outer);
            return;
        }
        let (d, t) = (n.c as usize, self.c.decls.get(n.c as usize).map_or(ERR, |d| self.c.vars.settle(d.ty)));
        if n.b != NONE {
            let r = self.given(n.b, t);
            if self.full && !self.dead {
                self.hand_over(r, self.regions[d], t, self.span(n.b));
                if n.op == BIG_TY && self.p.types[self.p.extra[n.a as usize + 3] as usize].0.has_static() && r != NONE { self.l.goal(r, Goal::Static, self.span(n.b)) }
            }
        }
        // Whatever this variable gets later must last for ever too.
        if self.full && n.b == NONE && self.regions[d] != NONE && n.op == BIG_TY && self.p.types[self.p.extra[n.a as usize + 3] as usize].0.has_static() {
            self.l.goal(self.regions[d], Goal::Static, (n.start, n.end));
        }
        let path = self.path_of[d];
        if path != NONE { self.event(if n.b != NONE { Event::Set(path) } else { Event::Declare(path) }) }
        self.keep_lasting(base, outer);
        if self.full { self.scope.push(n.c) }
    }
    /// End a `let`: its temporary values go away, but for those that last.
    fn keep_lasting(&mut self, base: usize, outer: Vec<u32>) {
        self.unwind(base);
        self.scope.append(&mut self.lasting);
        self.lasting = outer;
    }

    fn if_expr(&mut self, id: u32, mut n: Node) -> u32 {
        let t = self.c.ty(id);
        let value = if self.full { self.region(t, NONE) } else { NONE };
        let join = self.label();
        loop {
            let (yes, no) = (self.label(), self.label());
            // What a pattern in it binds, and looks at, is there until the end of the block.
            let base = self.scope.len();
            self.condition(n.a, yes, no);
            self.place(yes);
            self.one_of(n.b, value, t);
            self.kill(base);
            self.jump(join);
            self.place(no);
            self.unwind(base);
            if n.c == NONE { break }
            let e = self.node(n.c);
            if e.kind != K::If {
                self.one_of(n.c, value, t);
                break;
            }
            n = e;
        }
        self.jump(join);
        self.place(join);
        value
    }

    /// Branch on a bool expression. What each side of `&&`, `||` and `!` of these
    /// says about the other is known in the branches, as in rustc.
    fn condition(&mut self, id: u32, yes: u32, no: u32) {
        if self.dead { return }
        let n = self.node(id);
        match n.kind {
            K::And | K::Or => {
                let more = self.label();
                if n.kind == K::And { self.condition(n.a, more, no) } else { self.condition(n.a, yes, more) }
                self.place(more);
                self.condition(n.b, yes, no);
            }
            K::Not if matches!(self.node(n.a).kind, K::And | K::Or) => self.condition(n.a, no, yes),
            K::Is => self.fits(n, yes, no),
            _ => {
                let base = self.scope.len();
                self.value(id);
                self.unwind(base);
                self.end([yes, no]);
            }
        }
    }

    // -------------------------------------------- Solving

    /// Find out what may be without a value where, and report demands not met.
    fn solve(&mut self) {
        // Number paths so that those inside one follow it: `range[p]` is `p` and its parts.
        let mut range = vec![(0u32, 0u32); self.paths.len()];
        let mut count = 0;
        for d in 0..self.path_of.len() {
            if self.path_of[d] != NONE { self.number(self.path_of[d], &mut range, &mut count) }
        }
        // After those, a bit for each path that has ever had a value.
        let ever = count;
        let words = (2 * count as usize).div_ceil(64);
        let mut entry = vec![0u64; self.blocks.len() * words];
        let mut s = vec![0u64; words];
        let mut change = true;
        while change {
            change = false;
            for i in 0..self.order.len() {
                let b = self.order[i] as usize;
                s.copy_from_slice(&entry[b * words..][..words]);
                for e in self.blocks[b].start..self.blocks[b].end { step(self.events[e as usize], &mut s, &range, ever) }
                for t in self.blocks[b].to {
                    if t == NONE { continue }
                    for (to, from) in entry[t as usize * words..][..words].iter_mut().zip(&s) {
                        change |= *from & !*to != 0;
                        *to |= from;
                    }
                }
            }
        }
        for i in 0..self.order.len() {
            let b = self.order[i] as usize;
            s.copy_from_slice(&entry[b * words..][..words]);
            for e in self.blocks[b].start..self.blocks[b].end {
                let e = self.events[e as usize];
                let any = |s: &[u64], (from, to): (u32, u32)| (from..to).any(|i| s[i as usize / 64] >> (i % 64) & 1 != 0);
                match e {
                    Event::Need(p, at) if any(&s, range[p as usize]) => self.missing(p, at),
                    Event::NeedAround(p, at) => {
                        let (i, end) = range[p as usize];
                        // Its parents are the paths before it whose range includes it.
                        let root = range[self.path_of[self.paths[p as usize].decl as usize] as usize].0;
                        let around = range.iter().any(|r| r.0 >= root && r.0 < i && r.1 >= end && any(&s, (r.0, r.0 + 1)));
                        if around { self.missing(p, at) }
                    }
                    Event::Once(p, at) if any(&s, (ever + range[p as usize].0, ever + range[p as usize].0 + 1)) => {
                        let place = Place::new(self.paths[p as usize].decl, vec![]);
                        self.writable(&place, at);
                    }
                    _ => {}
                }
                step(e, &mut s, &range, ever);
            }
        }
    }

    fn number(&self, p: u32, range: &mut [(u32, u32)], count: &mut u32) {
        range[p as usize].0 = *count;
        *count += 1;
        let mut child = self.paths[p as usize].first;
        while child != NONE {
            self.number(child, range, count);
            child = self.paths[child as usize].next;
        }
        range[p as usize].1 = *count;
    }

    /// Report a use of something that may have no value. Once for each variable.
    fn missing(&mut self, p: u32, at: (u32, u32)) {
        let decl = self.paths[p as usize].decl;
        // Set apart from the reports of a missing `mut`.
        if self.told.contains(&(decl | 1 << 31)) { return }
        self.told.push(decl | 1 << 31);
        let d = self.c.decls[decl as usize];
        let name = self.text((d.start, d.end));
        // The last one before the use, or in a loop the last of all.
        let moves = || self.moves.iter().rev().filter(|m| m.0 == decl);
        self.diags.push(match moves().find(|m| m.1.1 <= at.0).or(moves().next()) {
            Some(&(_, m, _)) if self.tt.is_ref(self.c.vars.settle(d.ty)) => {
                let msg = format!("`{name}` was moved before this, because a `&mut` cannot be copied; pass on `&mut *{name}` there");
                diag_fix("use-after-move", at.0, at.1, msg, Some(insert(m.0, "&mut *", "borrow what it refers to again")))
            }
            Some(&(_, m, clone)) => {
                let msg = format!("`{name}`, or a part of it, was moved before this; borrow it there with `&`, or use `.clone()`");
                let clone = clone.then(|| insert(m.1, ".clone()", "move a copy instead"));
                diag_fix("use-after-move", at.0, at.1, msg, clone)
            }
            None => diag("uninitialised", at.0, at.1, format!("`{name}` may not have a value here")),
        });
    }
}

/// Follow one event. A set bit means that the path may have no value.
fn step(e: Event, s: &mut [u64], range: &[(u32, u32)], ever: u32) {
    let (p, missing) = match e { Event::Declare(p) | Event::Move(p) => (p, true), Event::Set(p) => (p, false), _ => return };
    let (from, to) = range[p as usize];
    for i in from..to {
        if missing { s[i as usize / 64] |= 1 << (i % 64) } else { s[i as usize / 64] &= !(1 << (i % 64)) }
    }
    let i = ever + from;
    match e {
        Event::Set(_) => s[i as usize / 64] |= 1 << (i % 64),
        Event::Declare(_) => s[i as usize / 64] &= !(1 << (i % 64)),
        _ => {}
    }
}

/// May two places share memory? Two elements of an array may be the same one.
fn overlap(a: &Place, b: &Place) -> bool {
    a.root == b.root && a.root != NONE && a.steps.iter().zip(&b.steps).all(|(a, b)| a == b)
}
