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
use crate::builtin::{self as method, METHODS, Takes};
use crate::check::{By, Checked, Over, Plan, first_part, says};
use crate::parse::*;
use crate::scan::insert;
use crate::types::*;
use crate::written::{ANON, Around, Generics, Lt};
use capture::Within;
use generic::Scope;
use crate::{AliasSig, FnSig, ImplSig, Known, Sig, StructSig, TraitSig, Type, diag, diag_fix};
use loans::{ALWAYS, EACH, How, LOOP, Loans};
use pon_ir::{Diag, Fix, SymId};
use regions::{Anon, EVER, Facts, NO, Names, Val, Way};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

mod capture;
mod deciding;
mod formed;
pub(crate) const ONLY_SOMETIMES: &str = "a temporary value that is only made in some cases cannot be kept by a reference; put it into a variable first, with `let`";
mod generic;
mod loans;
mod regions;
mod taking;

/// A step from a value to a part of it; anything smaller is a field's number.
const INDEX: u32 = u32::MAX;
/// No node.
const NOTHING: Node = Node { kind: K::Err, op: 0, flags: 0, start: 0, end: 0, a: NONE, b: NONE, c: NONE, depth: 0 };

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
    /// The regions that a reference to it cannot outlast: those of the references it is reached
    /// through, from the last `&` on.
    via: Vec<u32>,
    /// The value of `root`, or the one that it is reached from if that is NONE.
    whole: Val,
    /// What is there.
    val: Val,
    ty: Tv,
    /// It is part of a value of this type, which has a `drop` that must find all of it. That is so many steps
    /// from the root, none of them through a reference.
    within: Option<(Tv, u32)>,
}
const MORE: &str = "a closure before this keeps a whole variable here, of which Rust may keep only what the closure uses";
impl Place {
    fn new(root: u32, steps: Vec<u32>) -> Place {
        Place { root, steps, called: None, exclusive: false, frozen: false, shared: false, via: vec![], whole: NO, val: NO, ty: ERR, within: None }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Shared,
    Mut,
    /// Rust's two-phase borrow: only reads the place until the call begins.
    Waiting,
    /// Rust's shallow fake borrow for places tested by match patterns across a guard.
    Shallow,
}
/// Something that a call, operator or loop holds. For the walk in full, `val` is what it holds: a
/// value of type `ty`, or with `by` a reference to one, which is a `&mut` if that is true.
struct Borrow { place: Place, kind: Kind, val: Val, ty: Tv, by: Option<bool>, loan: u32, at: (u32, u32) }
impl Borrow {
    fn value(val: Val, ty: Tv, at: (u32, u32)) -> Borrow { Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, val, ty, by: None, loan: NONE, at } }
}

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
    /// The value of a variable is moved elsewhere.
    Gone(u32),
    /// A variable goes away, and its value, if it still has one, may use this region.
    End(u32, u32),
    /// What stands here may panic: then all of this chain in `Flow::ways` goes away.
    Panic(u32),
    /// The same, when it is known what still has a value: a number in `Flow::left`.
    Leave(u32),
}

struct Block { start: u32, end: u32, to: [u32; 2], used: bool }
#[derive(Clone, Copy)]
struct Turn {
    /// Where `continue` and `break` go.
    head: u32, exit: u32,
    /// The variables in scope from this one on are those of one turn.
    scope: usize,
    /// How many `let`s are not finished around it.
    lets: usize,
    /// Its value.
    value: Val, ty: Tv,
}

struct Flow<'p, 'a, 's> {
    p: &'p Parser<'a>,
    c: &'p Checked,
    body: u32,
    tt: &'p mut Types<'s>,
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
    /// What each declaration holds.
    held: Vec<Val>,
    /// The function that this is.
    sym: SymId,
    /// The lifetimes of the header, those of everything in a type that is a parameter, and what
    /// is returned.
    lives: Vec<u32>, rigid: Vec<u32>, ret: (Val, Tv),
    /// The regions of what the result hides.
    hides: Vec<Vec<u32>>,
    /// The type that is looked at is written in the body.
    in_body: bool,
    /// Only what a closure keeps counts, see `kept_in`.
    only_kept: bool,
    /// What `each_slot` is at is one of those that nobody asks for, see `Loans::quiet`. And which these are in each hidden type.
    quiet: bool,
    veils: Vec<(Tv, Rc<[bool]>)>,
    /// The types that are looked at must be well formed, and nothing follows from them.
    strict: bool,
    /// Regions of the header that must be the same for what it names. See `equate`.
    early: Vec<(u32, u32)>,
    /// Only what a declaration says is `'static` counts, not what follows from the types that it is given.
    only_ever: bool,
    /// Bounds that hold here though the header does not say so, and what names mean in them.
    promises: Vec<(&'s [crate::written::Bound], Scope)>,
    /// While the parameters of a function that hides something are looked at: the lifetimes that they leave out.
    left_out: Option<Vec<u32>>,
    /// Which call of a function with type parameters a node is.
    calls: Rc<[(u32, u32)]>,
    /// `Checked::says`, in order.
    says: Rc<[(u32, u32, u32)]>,
    /// Each impl that was visited with these exact types and regions.
    checked_bounds: HashSet<generic::Bounds>,
    /// What was found for `projected`: the regions of the type with this name in a trait.
    projections: HashMap<(generic::Bounds, Box<str>), Vec<u32>>,
    /// What is known of the lifetimes of declared types.
    known: Vec<(SymId, Arc<Facts>)>,
    /// How many lifetimes that are new ones for each call have a number.
    /// While a bound is looked at: the lifetimes that it declares with `for`, which stand for all if the flag is set, and else for one.
    declared_here: Option<(bool, Vec<(Lt, u32)>)>,
    each: u32,
    /// It is the body of a closure.
    within: Option<Within>,
    /// In a constant, what stands before this runs in any case. Otherwise it is 0.
    sure: u32,
    /// The number of the next temporary value.
    temp: u32,
    /// Those that may still use what they have when they go away, and where they stand.
    late: Vec<(u32, Val, (u32, u32))>,
    /// The nodes of temporary values, by number.
    made: Vec<(u32, u32)>,
    /// Those that must last for ever, as Rust lets them.
    keeps: Vec<u32>,
    /// Variables and temporary values in scope.
    scope: Vec<u32>,
    /// For each temporary value, after the declarations: its type.
    owned: Vec<Tv>,
    /// Finished operands that a `drop` has to look at if what is made after them does not end: where they are
    /// in `borrows`, and their number in `scope`.
    pending: Vec<(u32, u32)>,
    /// What goes away when something panics, the last first: a variable or temporary value, and what follows.
    ways: Vec<(u32, u32)>,
    /// `scope` as it was when a way was last needed, and the way from each on.
    way: Vec<(u32, u32)>,
    left: Vec<loans::Left>,
    /// The regions that the `drop` of a variable or temporary value may use.
    ending: Vec<Option<Val>>,
    /// For each `let` that is not finished: how much was in scope before it, and its temporary values that last as
    /// long as the variable.
    lets: Vec<(usize, Vec<u32>)>,
    /// What the pattern before the current guard binds.
    guarded: Vec<u32>,
    /// The references among them that the arm goes on with.
    bound: Vec<u32>,
    /// The part of each `|` in a pattern that is bound, if that is known.
    chosen: Vec<(u32, u32)>,
    /// The line of the file that the function's text starts on.
    first_line: u32,
}

/// The header of the function: its number, its declaration, and the type of its result.
pub type Head<'h> = (SymId, &'h FnSig, Tv);

/// Find out what closures keep, by the plan if there is one, and check the function if there is none.
pub fn check(p: &mut Parser, c: &mut Checked, tt: &mut Types, head: Head, body: u32, first_line: u32, plan: Option<&Plan>) {
    // Pattern projections depend on the checked shape of the scrutinee.
    if !p.diags.is_empty() && (!p.pats.is_empty() || !c.inner.is_empty()) { return }
    tt.settle_found();
    if !c.inner.is_empty() {
        capture::closures(p, c, tt, head, plan, first_line);
    }
    if plan.is_some() || tt.is_over() { return }
    let known = listed(c);
    let mut f = walk(p, c, tt, head, body, first_line, c.keeps, None, known.clone());
    if f.clash { f.give_room(); f = walk(p, c, tt, head, body, first_line, true, None, known) }
    let (mut diags, keeps) = (std::mem::take(&mut f.diags), std::mem::take(&mut f.keeps));
    f.give_room();
    // After other errors, only what does not depend on them is worth telling.
    if !p.diags.is_empty() { diags.retain(|d| matches!(d.code, "missing-mut" | "immutable-reference")) }
    p.diags.extend(diags);
    c.keep(p, &keeps);
}

/// The memory of the longest lists of a walk, for that of the next function: nearly every function needs all of them.
#[derive(Default)]
struct Room { l: Loans, events: Vec<Event>, blocks: Vec<Block>, order: Vec<u32>, scope: Vec<u32>, way: Vec<(u32, u32)>, ways: Vec<(u32, u32)>, ending: Vec<Option<Val>>, path_of: Vec<u32>, held: Vec<Val> }
thread_local! { static ROOM: std::cell::RefCell<Room> = std::cell::RefCell::default() }

#[allow(clippy::too_many_arguments)]
fn start<'p, 'a, 's>(p: &'p Parser<'a>, c: &'p Checked, tt: &'p mut Types<'s>, (sym, ret): (SymId, Tv), body: u32, first_line: u32, full: bool, within: Option<Within>, listed: Listed) -> Flow<'p, 'a, 's> {
    let sure = if within.is_none() && is_constant(tt, sym) { p.nodes.iter().filter_map(|n| divides(p, n)).min().unwrap_or(u32::MAX) } else { 0 };
    Flow {
        p, c, body, tt, diags: vec![], paths: vec![], path_of: vec![], events: vec![], blocks: vec![], order: vec![],
        dead: true, borrows: vec![], loops: vec![], told: vec![], moves: vec![],
        full, clash: false, l: Loans::default(), held: vec![], sym, lives: vec![], rigid: vec![], ret: (NO, ret), hides: vec![], in_body: false, early: vec![], only_kept: false, quiet: false, veils: vec![], strict: false, only_ever: false, promises: vec![], left_out: None, known: vec![], each: 0, declared_here: None, within,
        checked_bounds: HashSet::new(),
        projections: HashMap::new(),
        calls: listed.0, says: listed.1,
        sure, temp: c.decls.len() as u32, late: vec![], made: vec![], keeps: vec![], scope: vec![], owned: vec![], pending: vec![], ways: vec![], way: vec![], left: vec![], ending: vec![], lets: vec![], guarded: vec![], bound: vec![], chosen: vec![], first_line,
    }
}
/// What is known of the lifetimes of the types of a file, for all of its functions.
pub(crate) type AllFacts = HashMap<SymId, Arc<Facts>>;
/// What every walk of a function looks things up in: `Flow::calls` and `Flow::says`.
type Listed = (Rc<[(u32, u32)]>, Rc<[(u32, u32, u32)]>);
fn listed(c: &Checked) -> Listed {
    let mut says = c.says.clone();
    says.sort_unstable();
    let mut calls: Vec<(u32, u32)> = c.calls.iter().enumerate().map(|(i, c)| (c.node, i as u32)).collect();
    calls.sort_unstable();
    (calls.into(), says.into())
}
fn is_constant(tt: &Types, sym: SymId) -> bool { sym == crate::instance::NOBODY || crate::sigs_fixed(tt.sigs, sym) == Some(true) }
/// Where the code begins that only runs in some cases because of this node.
fn divides(p: &Parser, n: &Node) -> Option<u32> {
    let after = |id: u32| Some(p.nodes[id as usize].end);
    match n.kind {
        K::If | K::Match | K::And | K::Or | K::Assert => after(n.a),
        K::Bind if n.c != NONE => after(n.b),
        K::While | K::Loop => Some(n.start),
        _ => None,
    }
}
/// A declaration whose types must keep what lifetimes demand of each other.
pub enum Header<'h> { Impl(&'h ImplSig), /** An `impl` without a trait. */ Block(&'h Around), Trait(&'h TraitSig), Fields(&'h StructSig, &'h Generics), Function(&'h FnSig) }
/// A function of an `impl` and the one of its trait, for whose own type parameters the same types stand.
pub struct Method<'h, 's> {
    pub s: &'h ImplSig, pub f: &'h FnSig, pub of: SymId, pub w: &'s FnSig, pub is: &'h crate::traits::Trait,
    pub here: &'h [Tv], pub there: &'h [Tv],
    /// The lifetimes of both that are given by the same argument.
    pub lives: Vec<(usize, usize)>,
}
/// What the function of an `impl` asks for that does not follow from what the trait says.
pub fn asks_more<'s>(tt: &mut Types<'s>, sym: SymId, m: &Method<'_, 's>) -> Result<Option<String>, String> {
    let (p, c) = (Parser::new("", None), Checked::default());
    let mut f = start(&p, &c, tt, (sym, ERR), NONE, 0, true, None, Listed::default());
    f.dead = false;
    let what = f.method_asks(m);
    match f.diags.first() { Some(d) => Err(d.message.clone()), None => Ok(what) }
}
/// Does it say itself all that the types in it need, and does an `impl` do what its trait asks for? `tt` knows its type
/// parameters. Or else what is wrong.
pub fn formed(tt: &mut Types, sym: SymId, of: Header, at: (u32, u32)) -> Result<(), (&'static str, String)> {
    let (p, c) = (Parser::new("", None), Checked::default());
    let mut f = start(&p, &c, tt, (sym, ERR), NONE, 0, true, None, Listed::default());
    f.dead = false;
    if f.header_formed(&of, at) { return Ok(()) }
    if let Some(d) = f.diags.iter().find(|d| d.code == "unsupported") { return Err(("unsupported", d.message.clone())) }
    let said = f.unsaid().map(|(a, b)| format!("`{a}` must last at least as long as `{b}` for the types here; say so, as in `{a}: {b}`"));
    if is_constant(f.tt, sym) { return Err(("borrowed-too-short", said.unwrap_or_else(|| "a reference in a constant lasts for ever if nothing else is written, but what is behind this one does not; give it the same lifetime, or a bound such as `T: 'static`".into()))) }
    Err(("wrong-lifetime", said.unwrap_or_else(|| match of {
        Header::Impl(s) => format!("something here does not last as long as `{}` asks for, or as a reference to it", s.of.name),
        _ => "something here does not last as long as a type or trait asks for, or as a reference to it".into(),
    })))
}

fn walk<'p, 'a, 's>(p: &'p Parser<'a>, c: &'p Checked, tt: &'p mut Types<'s>, head: Head, body: u32, first_line: u32, full: bool, within: Option<Within>, listed: Listed) -> Flow<'p, 'a, 's> {
    let mut f = start(p, c, tt, (head.0, head.2), body, first_line, full, within, listed);
    // The body of a closure has to do with few of the variables, and there may be many closures.
    let decls = f.within.as_ref().map(|w| w.decls.clone());
    if let Some(w) = &mut f.within { f.path_of = std::mem::take(&mut w.room.0) } else { f.take_room() }
    f.path_of.resize(c.decls.len(), NONE);
    for k in 0..decls.as_ref().map_or(c.decls.len(), |d| d.len()) {
        let i = decls.as_ref().map_or(k as u32, |d| d[k]);
        let d = &c.decls[i as usize];
        let t = f.tt.vars.settle(d.ty);
        let tracked = !d.init || !f.tt.is_copy(&f.tt.vars, t) && (full || !f.tt.is_ref(t));
        if tracked { f.path_of[i as usize] = f.paths.len() as u32; f.paths.push(Path { decl: i, field: NONE, first: NONE, next: NONE }) }
    }
    let entry = f.label();
    f.blocks[entry as usize].used = true;
    f.place(entry);
    if f.within.is_some() { f.enter_closure(head.1.generics.as_ref().map_or(0, |g| g.lives.len())) } else if full { f.enter_function(head.1); }
    let value = f.value(body);
    if f.within.is_some() { f.made_itself(value) }
    // All references in the value of a constant last for ever.
    if full && head.0 == crate::instance::NOBODY && f.within.is_none() { for r in f.regions_of(value).to_vec() { f.l.flow(r, ALWAYS, f.span(f.tail(body))) } }
    f.leave(value, f.span(f.tail(body)));
    f.dead = false;
    if f.clash || f.within.as_ref().is_some_and(|w| w.record) { return f }
    if !f.paths.is_empty() { f.solve() }
    if full { f.solve_loans() }
    f
}

impl<'p> Flow<'p, '_, '_> {
    /// The call of a function with type parameters that this node is; the last one if there are several.
    fn call_at(&self, id: u32) -> Option<&'p crate::check::Called> {
        let i = self.calls.partition_point(|c| c.0 <= id).checked_sub(1)?;
        let (node, k) = self.calls[i];
        (node == id).then(|| &self.c.calls[k as usize])
    }
    fn take_room(&mut self) {
        let r = ROOM.take();
        (self.l, self.events, self.blocks, self.order, self.scope) = (r.l, r.events, r.blocks, r.order, r.scope);
        (self.way, self.ways, self.ending, self.path_of, self.held) = (r.way, r.ways, r.ending, r.path_of, r.held);
    }
    /// This is over, and the next one can have the memory. That of a very long function goes back at once.
    fn give_room(&mut self) {
        if self.events.capacity() > 1 << 14 { return }
        macro_rules! empty { ($($f:ident)*) => { $(let mut $f = std::mem::take(&mut self.$f); $f.clear();)* } }
        empty!(l events blocks order scope way ways ending path_of held);
        ROOM.set(Room { l, events, blocks, order, scope, way, ways, ending, path_of, held });
    }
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

    fn behind_type(&self, t: Tv) -> Tv { let t = self.tt.vars.settle(t); if self.tt.is_ref(t) { self.tt.get(t).map_or(t, |d| self.tt.vars.settle(d.elem)) } else { t } }
    /// Regions for the lifetimes of the header, the parameters and all variables.
    /// Gives what names mean in its result.
    fn enter_function(&mut self, sig: &FnSig) -> Option<Scope> {
        self.l.region(NONE);
        self.l.pool.push(ALWAYS);
        let at = (0, 0);
        let mut all: Vec<Vec<Lt>> = vec![];
        for p in &sig.params { let mut list = vec![]; self.tt.lifetimes(p, &mut list); all.push(list) }
        let count = sig.generics.as_ref().map_or(0, |g| g.lives.len());
        if count + self.tt.params.len() + all.iter().flatten().filter(|l| **l == ANON).count() > loans::MAX_LIVES {
            let (s, e) = if self.body == NONE { at } else { self.span(self.body) };
            self.diags.push(diag("unsupported", s, e.min(s + 1), "functions with so many lifetimes are not supported".into()));
            self.know_nothing();
            return None;
        }
        for i in 0..count {
            let param = all.iter().position(|l| l.contains(&(crate::written::FIRST + i as Lt))).map_or(NONE, |p| p as u32);
            let r = self.l.outer(param);
            self.lives.push(r);
        }
        let named = self.lives.clone();
        // `T::A` gets its number where it is first met.
        for t in sig.generics.iter().flat_map(|g| g.lasting.iter().map(|l| &l.0).chain(&g.loose)).filter(|t| !matches!(t, Type::Param(_) | Type::Opaque(_))) { let _ = self.tt.resolve_unsized(t); }
        for i in 0..self.tt.params.len() {
            // The first parameter that has something of this type.
            let of = |p: &Type| { let mut has = false; p.walk(&mut |t| has |= matches!(t, Type::Param(k) if self.tt.frame.env.get(*k as usize) == Some(&(PARAM + i as u32)))); has };
            let param = sig.params.iter().position(of).map_or(NONE, |p| p as u32);
            let r = self.l.outer(param);
            self.rigid.push(r);
        }
        let env = self.tt.frame.env.clone();
        let types: Vec<Vec<u32>> = env.iter().map(|t| if is_param(*t) { vec![self.rigid[(*t - PARAM) as usize]] } else { vec![] }).collect();
        let names = Names { of: self.sym, env: &env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: true, at, hidden: None };
        self.relies(sig.generics.as_deref(), names);
        self.promised(self.tt.frame.bounds);
        // Who uses an `impl` has seen to its header.
        if let Some(a) = sig.generics.as_ref().and_then(|g| g.around.as_ref()).filter(|a| !a.gen_.is_empty() && a.this != Type::Param(0)) {
            for t in a.of.iter().flat_map(|of| &of.args).chain([&a.this]) { self.annotate(t, ERR, names, &mut vec![]) }
        }
        let mut result = ALWAYS;
        let elided = self.tt.elided(sig).ok();
        for (i, p) in sig.params.iter().enumerate() {
            let mut out = vec![];
            let mut anon = Anon::Outer(i as u32);
            if let Some((e, l)) = elided && e == i {
                if l == ANON { let r = self.l.outer(i as u32); anon = Anon::Is(r); result = r } else { result = self.life(l, &named) }
            }
            self.annotate(p, ERR, Names { anon, ..names }, &mut out);
            let v = self.pooled(&out);
            self.held.push(v);
            self.scope.push(i as u32);
        }
        let mut out = vec![];
        let names = Names { anon: Anon::Is(result), ..names };
        self.hides = self.tt.hiding.clone().into_iter().map(|t| self.new_run(t)).collect();
        self.l.hidden = self.hides.concat();
        // Nobody sees to the type of a constant but itself.
        self.annotate(&sig.ret, ERR, Names { sound: !is_constant(self.tt, self.sym), ..names }, &mut out);
        self.ret.0 = self.pooled(&out);
        self.l.allow();
        let scope = Scope { of: self.sym, env: env.clone(), named: named.clone(), types: types.clone(), anon: names.anon, hidden: None };
        if self.body == NONE { return Some(scope) }
        // This must be so, but nobody who calls the function sees to it.
        if let Some(g) = sig.generics.as_ref().filter(|g| !g.opaque.is_empty()) { self.hide(g, names) }
        for (i, d) in self.c.decls.iter().enumerate().skip(sig.params.len()) {
            let v = self.fresh(self.tt.vars.settle(d.ty), i as u32);
            self.held.push(v);
        }
        Some(scope)
    }
    /// Go through the rest only to see it, without anything known of the values.
    fn know_nothing(&mut self) {
        self.held.resize(self.c.decls.len(), NO);
        self.dead = true;
    }
    fn life(&self, l: Lt, named: &[u32]) -> u32 { if !(crate::written::FIRST..crate::written::LINK).contains(&l) { ALWAYS } else { named[(l - crate::written::FIRST) as usize] } }

    /// Give the variable or value `to` the value `from`.
    fn hand_over(&mut self, from: Val, to: Val, t: Tv, at: (u32, u32)) {
        self.defines(to);
        self.uses(from, at);
        self.relate(from, to, t, false, at);
    }
    /// The value of a branch or `break` becomes that of the whole.
    fn one_of(&mut self, id: u32, to: Val, t: Tv) {
        let (v, at) = (self.value(id), self.span(self.tail(id)));
        self.hand_over(v, to, t, at);
        if v != NO && to != NO { self.l.joins.push((to, v, at)) }
    }
    /// Is it an array without elements? Of all values, only that lasts behind `&mut` too.
    fn is_empty(&self, id: u32) -> bool { self.tt.get(self.c.ty(id)).is_some_and(|d| d.kind == crate::types::Kind::Array && d.len == 0) }
    /// Does rustc make this value last for ever if that is needed?
    fn lasts_anyway(&self, id: u32, sure: u32) -> bool {
        // There is nothing in a closure that keeps nothing.
        if let n @ Node { kind: K::Closure, c, .. } = self.node(id) { return self.c.inner.get(c as usize).is_some_and(|i| i.keeps.is_empty()) && !crate::consts::formats(self.p, n) }
        let types = crate::consts::Typed { tys: &self.c.tys, vars: &self.tt.vars, tt: self.tt, wraps: None };
        crate::consts::lasts(self.p, types, id, sure)
    }
    /// A temporary value that can be borrowed.
    fn temporary(&mut self, t: Tv) -> u32 {
        self.temp += 1;
        self.owned.push(t);
        self.scope.push(self.temp - 1);
        self.temp - 1
    }
    /// The type of a variable or temporary value.
    fn type_of(&self, v: u32) -> Tv { self.c.decls.get(v as usize).map_or_else(|| self.owned[v as usize - self.c.decls.len()], |d| d.ty) }
    fn must_free(&mut self, t: Tv) -> bool { self.tt.sure(t, |tt| tt.owns(&tt.vars, t) && !tt.is_copy(&tt.vars, t)) }
    /// A finished operand of type `ty`, which goes away if what follows it does not end.
    fn operand(&mut self, val: Val, ty: Tv, at: (u32, u32)) {
        if self.full && !self.dead && val != NO && self.ends_late(ty) {
            let v = self.temporary(ty);
            self.late.push((v, val, at));
            self.pending.push((self.borrows.len() as u32, v));
        }
        self.borrows.push(Borrow::value(val, ty, at));
    }
    /// The same for something whose `drop` counts as one that may use all that is in it.
    fn held_operand(&mut self, val: Val, ty: Tv, at: (u32, u32)) {
        if self.full && !self.dead && val != NO {
            let v = self.temporary(ty);
            self.late.push((v, val, at));
            self.pending.push((self.borrows.len() as u32, v));
            let all: Vec<u32> = self.regions_of(val).iter().copied().filter(|r| !self.l.is_quiet(*r)).collect();
            let all = self.pooled(&all);
            self.ends_with(v, all);
        }
        self.borrows.push(Borrow::value(val, ty, at));
    }
    /// What is on the stack from `base` on is used up.
    fn let_go(&mut self, base: usize) {
        self.borrows.truncate(base);
        while let Some(&(_, v)) = self.pending.last().filter(|p| p.0 as usize >= base) {
            self.pending.pop();
            if let Some(i) = self.scope.iter().rposition(|x| *x == v) { self.scope.remove(i); }
        }
    }
    /// As in rustc, everything that is called, checked or repeated can panic. Then what is in scope goes away:
    /// what has a `drop` may use what it has, and what is freed must not be borrowed by that. Other
    /// variables stay until the function is left, when only the caller can still have a loan of them.
    fn panics(&mut self) {
        if !self.full || self.dead || self.within.as_ref().is_some_and(|w| w.record) { return }
        let lasting = self.lets.iter().any(|l| !l.1.is_empty());
        let scope = if lasting { self.in_scope(0, 0) } else { std::mem::take(&mut self.scope) };
        let same = scope.iter().zip(&self.way).take_while(|(a, b)| **a == b.0).count();
        self.way.truncate(same);
        for i in same..scope.len() {
            let (v, next) = (scope[i], self.way.last().map_or(NONE, |w| w.1));
            let goes = (self.must_free(self.type_of(v)) || self.ended(v) != NO) && self.keeper(v).is_none();
            let way = if goes { self.ending(v); self.ways.push((v, next)); self.ways.len() as u32 - 1 } else { next };
            self.way.push((v, way));
        }
        if !lasting { self.scope = scope }
        let way = self.way.last().map_or(NONE, |w| w.1);
        if !matches!(self.events.last(), Some(Event::Panic(w)) if *w == way) || self.order.last().is_some_and(|b| self.blocks[*b as usize].start as usize == self.events.len()) { self.event(Event::Panic(way)) }
    }
    /// It panics, or ends the program.
    fn stop(&mut self) { self.panics(); self.end([NONE; 2]) }
    /// The regions that the `drop` of this variable or temporary value may use.
    fn ending(&mut self, v: u32) -> Val {
        if let Some(Some(e)) = self.ending.get(v as usize) { return *e }
        let val = self.held_by(v).0;
        let t = self.type_of(v);
        let e = if val == NO || !self.ends_late(t) { NO } else {
            let mut all = vec![];
            self.looked_at(t, val, &mut vec![], &mut all);
            all.retain(|r| !self.l.is_quiet(*r));
            self.pooled(&all)
        };
        self.ends_with(v, e);
        e
    }
    fn ends_with(&mut self, v: u32, e: Val) {
        if self.ending.len() <= v as usize { self.ending.resize(v as usize + 1, None) }
        self.ending[v as usize] = Some(e);
    }
    /// The same if that was found out before.
    fn ended(&self, v: u32) -> Val { self.ending.get(v as usize).copied().flatten().unwrap_or(NO) }
    /// Everything in scope from `base` on goes away.
    fn kill(&mut self, base: usize) {
        if !self.full || self.dead { return }
        // A `drop` can panic too.
        if base > 0 && (base..self.scope.len()).any(|i| self.must_free(self.type_of(self.scope[i]))) { self.panics() }
        for i in (base..self.scope.len()).rev() { self.leaves(self.scope[i]) }
    }
    /// The same when it is left early, where the last `let`s are not finished, from that number on.
    fn kill_early(&mut self, base: usize, lets: usize) {
        if !self.full || self.dead { return }
        if base > 0 { self.panics() }
        let gone = self.in_scope(base, lets);
        self.goes(&gone);
    }
    /// What is in scope, from `base` and that unfinished `let` on.
    fn in_scope(&self, base: usize, lets: usize) -> Vec<u32> {
        let mut all = vec![];
        let mut lets = self.lets[lets..].iter().peekable();
        for i in base..=self.scope.len() {
            while let Some(l) = lets.next_if(|l| l.0 <= i) { all.extend(&l.1) }
            all.extend(self.scope.get(i));
        }
        all
    }
    fn goes(&mut self, gone: &[u32]) {
        for &v in gone.iter().rev() { self.leaves(v) }
    }
    fn leaves(&mut self, v: u32) {
        // Its drop comes first, and uses what is in it: who borrows it must not be in there.
        let a = self.l.access(v, &[], How::Dead, (0, 0));
        self.event(Event::Check(a));
        if self.ending(v) != NO { self.ends(v) }
    }
    /// This variable or temporary value goes away.
    fn ends(&mut self, v: u32) {
        let held = self.ending(v);
        for i in 0..held.n { self.event(Event::End(self.l.pool[(held.at + i) as usize], v)) }
        self.empty(v);
    }
    /// It has no value any more, so its regions are nobody's until it gets one.
    fn empty(&mut self, v: u32) {
        self.defines(self.held_by(v).0);
        self.event(Event::Gone(v));
    }
    /// What this variable or temporary value holds, and where it stands.
    fn held_by(&self, v: u32) -> (Val, (u32, u32)) {
        if let Some(d) = self.c.decls.get(v as usize) { return (self.held[v as usize], (d.start, d.end)) }
        self.late.iter().find(|t| t.0 == v).map_or((NO, (0, 0)), |t| (t.1, t.2))
    }
    fn unwind(&mut self, base: usize) { self.kill(base); self.scope.truncate(base) }
    /// Return from the function.
    fn leave(&mut self, value: Val, at: (u32, u32)) {
        if value != NO && !self.dead {
            let (ret, t) = self.ret;
            self.l.returned.push((value, at));
            self.relate(value, ret, t, false, at);
        }
        self.uses(value, at);
        self.kill_early(0, 0);
        self.end([NONE; 2]);
    }
    /// Put together a value of type `t` from these expressions: the part with that number, or an
    /// element for NONE.
    #[inline(never)]
    fn repeat(&mut self, id: u32, n: Node, at: (u32, u32)) -> Val {
        let t = self.c.ty(id);
        if n.op != VEC && self.node(n.b).kind != K::Number && self.tt.get(t).is_some_and(|d| d.len == 0) {
            // The value is dropped, so nothing is borrowed by the array.
            self.value(n.a);
            let r = self.fresh(t, NONE);
            self.defines(r);
            return r;
        }
        let r = self.collect(t, &[(n.a, NONE)], at);
        if n.op == VEC {
            let base = self.borrows.len();
            self.operand(r, self.tt.get(t).map_or(ERR, |d| d.elem), at);
            self.value(n.b);
            self.let_go(base);
            self.panics();
            if self.full && !self.dead && self.tt.custom_for_some() { let run = self.regions_of(r).to_vec(); self.by_hand(t, &mut &run[..], &[Known::Clone], at, 0) }
        }
        r
    }
    fn collect(&mut self, t: Tv, parts: &[(u32, u32)], at: (u32, u32)) -> Val { self.collect_with(t, parts, NOTHING, at) }
    /// `n`: the struct literal.
    fn collect_with(&mut self, t: Tv, parts: &[(u32, u32)], n: Node, at: (u32, u32)) -> Val {
        let base = self.borrows.len();
        for &(e, i) in parts {
            let want = if i == NONE { self.tt.get(t).map_or(ERR, |d| self.tt.vars.settle(d.elem)) } else { self.part_type(t, i) };
            // The quick walk does not see what is borrowed for longer than its own expression.
            self.clash |= !self.full && self.node(e).kind != K::Str && self.tt.holds(&self.tt.vars, want);
            let val = self.value(e);
            self.operand(val, want, self.span(e));
        }
        let more = if n.op & REST != 0 { self.other_fields(n, t) } else { vec![] };
        let r = if self.dead { NO } else { self.fresh(t, NONE) };
        self.defines(r);
        if self.full { self.use_from(base, at) }
        if self.full && !self.dead {
            for (&(e, i), k) in parts.iter().chain(&more).zip(base..) {
                let (from, want) = (self.borrows[k].val, self.borrows[k].ty);
                let to = if i == NONE { r } else { self.part_val(t, i, r) };
                self.relate(from, to, want, false, self.span(e));
            }
            if let Some(sym) = self.tt.as_struct(t).filter(|s| s.closure.is_none()).map(|s| s.sym) {
                let (named, types) = self.arguments_in(t, r);
                if self.facts(sym).lasting.iter().any(|l| l.1 < crate::written::FIRST) { self.tie(t, &self.regions_of(r).to_vec(), at) }
                self.lasting(sym, &named, &types, |f| f.tt.as_struct(t).map_or(vec![], |s| s.args.clone()), at);
            }
        }
        self.let_go(base);
        r
    }

    /// The fields of a struct that come from the value after `..`, as `collect` wants them.
    #[inline(never)]
    fn other_fields(&mut self, n: Node, t: Tv) -> Vec<(u32, u32)> {
        let Some((e, fields)) = self.p.rest_of(n, self.tt.as_struct(t).map_or(0, |s| s.count)) else { return vec![] };
        let place = self.find(e, false);
        fields.into_iter().map(|i| {
            let mut p = place.clone();
            self.into_part(&mut p, i);
            let want = p.ty;
            self.clash |= !self.full && self.tt.holds(&self.tt.vars, want);
            let val = if self.dead { NO } else { self.take_at(&p, want, self.span(e), false) };
            self.operand(val, want, self.span(e));
            (e, i)
        }).collect()
    }

    // -------------------------------------------- Places

    fn node(&self, id: u32) -> Node { self.p.nodes[id as usize] }
    fn span(&self, id: u32) -> (u32, u32) { let n = &self.p.nodes[id as usize]; (n.start, n.end) }
    fn text(&self, (s, e): (u32, u32)) -> String { String::from_utf8_lossy(&self.p.piece(s, e)).into_owned() }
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

    /// Work out which place an expression names, evaluating the indexes in it. With
    /// `change`, it is about to be changed. Other expressions are evaluated, and give
    /// a temporary value.
    fn find(&mut self, id: u32, change: bool) -> Place {
        let n = self.node(id);
        match n.kind {
            K::Path => {
                let (val, ty) = if n.c == NONE { (NO, ERR) } else { (self.held.get(n.c as usize).copied().unwrap_or(NO), self.tt.vars.settle(self.c.decls[n.c as usize].ty)) };
                Place { whole: val, val, ty, ..Place::new(n.c, vec![]) }
            }
            K::Field => { let mut p = self.behind(n.a, change); self.into_part(&mut p, n.b); p }
            K::Deref => {
                let p = self.behind(n.a, change);
                if self.tt.as_struct(self.c.ty(n.a)).is_some_and(|s| !crate::instance::is_box(s.sym)) { self.panics() }
                p
            }
            K::Index | K::Part => {
                let mut p = self.behind(n.a, change);
                if p.called.is_none() && (n.kind == K::Part || self.tt.kind(p.ty) == Some(crate::types::Kind::Vec)) { p.called = Some(p.steps.len() as u32) }
                // Calls of `Index` get the value before the index, the others after it.
                let early = p.called == Some(p.steps.len() as u32);
                if early { self.need(&p, self.span(n.a)) }
                let base = self.borrows.len();
                self.hold(&p, n, change);
                for i in if n.kind == K::Part { [n.b, n.c] } else { [n.b, NONE] } { if i != NONE { self.value(i); } }
                self.release(base, NO, (n.start, n.end));
                self.panics();
                // Even `let _ = a[0];` looks at `a`.
                if !early { self.need(&p, self.span(n.a)); self.touch(&p, self.span(n.a)) }
                self.into_element(&mut p);
                // Of `a[i..j]` that was the step to all of its elements.
                if n.kind == K::Part { p.ty = self.behind_type(self.c.ty(id)) }
                p
            }
            K::Raw if !self.full && n.op == crate::parse::special::PTR_REF => {
                self.value(id);
                let t = self.c.ty(id);
                let frozen = self.tt.kind(t) == Some(crate::types::Kind::Ref);
                Place { frozen, exclusive: !frozen, ty: t, ..Place::new(NONE, vec![]) }
            }
            K::Ref if !self.full => {
                let mutable = n.op & PASS_MUT != 0;
                let mut p = self.find(n.a, mutable);
                // `&mut &a[..]` changes the reference, which is a value of its own, and not what that leads to.
                if mutable && matches!(self.node(n.a).kind, K::Ref | K::Method) && self.refers(n.a) { self.clash = true } else if mutable { self.writable(&p, self.span(id)) }
                (p.exclusive, p.frozen) = (p.exclusive || mutable, !mutable);
                p
            }
            // `s.trim()` and others that give a part of their receiver.
            K::Method if !self.full && self.refers(id) => { let mut p = self.behind(n.a, false); p.steps.push(INDEX); (p.frozen, p.ty) = (true, self.behind_type(self.c.ty(id))); p }
            _ => {
                let value = self.value(id);
                let lasts = self.full && !self.dead && (!change || self.is_empty(id)) && self.lasts_anyway(id, self.sure);
                // In a constant it lasts in any case, and nothing is in an array without elements.
                let root = if !self.full || self.dead || lasts && (change || self.sure > 0) { NONE } else { self.temporary(self.c.ty(id)) };
                if root != NONE { self.made.push((root, id)) }
                if !lasts && root != NONE && value != NO && self.ends_late(self.c.ty(id)) { self.late.push((root, value, self.span(id))) }
                Place { whole: value, val: value, ty: self.c.ty(id), ..Place::new(root, vec![]) }
            }
        }
    }
    /// In `a[i][j]`, evaluating `j` must not change what `a[i]` is. `n` is an Index or Part
    /// of `p`.
    fn hold(&mut self, p: &Place, n: Node, change: bool) {
        let simple = |i: u32| i == NONE || matches!(self.node(i).kind, K::Lit | K::Const | K::Number | K::Path);
        let simple = simple(n.b) && (n.kind != K::Part || simple(n.c));
        // The quick walk does not see the reference in `(&a)[i]`.
        self.clash |= !self.full && !simple && (p.frozen || p.exclusive);
        if p.called.is_none() && (!p.steps.contains(&INDEX) || !p.steps.contains(&DEREF)) { return }
        let kind = if p.called.is_some() && (change || p.exclusive) { Kind::Mut } else { Kind::Shared };
        let at = self.span(n.a);
        self.access(if kind == Kind::Mut { Access::Borrow } else { Access::Read }, p, at);
        if self.full && simple { return }
        let mut val = NO;
        if self.full {
            val = self.regions_for(1 + p.val.n as usize, NONE);
            self.lend(p, kind, at, val);
        }
        // Nor may the reference be made to lead elsewhere.
        if self.full && p.called.is_none() && p.root != NONE && p.steps.contains(&DEREF) {
            self.lend(&Place::new(p.root, vec![]), Kind::Shared, at, val.sub(0, 1));
        }
        let place = Place { called: p.called, ..Place::new(p.root, p.steps.clone()) };
        self.borrows.push(Borrow { place, kind, ..Borrow::value(val, ERR, at) });
    }
    /// The same, or what it refers to if it is a reference.
    fn behind(&mut self, id: u32, change: bool) -> Place {
        let t = self.c.ty(id);
        if t == REF_STR {
            // A closure keeps what it leads to, not the variable.
            if self.within.as_ref().is_some_and(|w| w.record) && self.is_place(id) {
                let mut p = self.find(id, false);
                self.into_target(&mut p);
                p.frozen = change;
                self.access(Access::Read, &p, self.span(id));
                return p;
            }
            let v = self.value(id);
            let mut p = Place { whole: v, val: v, ty: t, ..Place::new(NONE, vec![]) };
            // Without the loans, what a literal refers to belongs to nobody.
            if self.full { self.into_target(&mut p) } else { (p.shared, p.ty) = (true, STR) }
            p.frozen = change;
            return p;
        }
        let is_ref = self.tt.is_ref(t);
        if self.full && is_ref && !self.is_place(id) {
            let v = self.value(id);
            let mut p = Place { whole: v, val: v, ty: t, ..Place::new(NONE, vec![]) };
            self.into_target(&mut p);
            (p.frozen, p.exclusive) = (p.shared, !p.shared);
            return p;
        }
        let mut p = self.find(id, change);
        if is_ref && self.is_place(id) {
            // A `&` on the way from a `&mut`.
            p.frozen |= p.exclusive && self.tt.kind(t) == Some(crate::types::Kind::Ref);
            self.into_target(&mut p)
        } else if is_ref { (p.ty, p.frozen) = (self.behind_type(t), p.frozen || self.tt.kind(t) == Some(crate::types::Kind::Ref)) }
        p
    }
    /// Use what leads to a place.
    fn touch(&mut self, p: &Place, at: (u32, u32)) {
        if !self.full { return }
        self.uses(p.whole, at);
    }
    /// Copy the value at a place.
    fn copy(&mut self, p: &Place, t: Tv, at: (u32, u32)) -> Val {
        self.access(Access::Read, p, at);
        self.need(p, at);
        if !self.full || self.dead { return NO }
        let r = self.fresh(t, NONE);
        self.defines(r);
        self.relate(p.val, r, t, false, at);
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

    /// The paths that a place consists of: several for a part of an array.
    fn paths(&mut self, p: &Place) -> Vec<u32> {
        let (from, to) = p.steps.last().filter(|s| **s >> 28 == SPAN >> 28).map_or((0, 0), |s| ends(*s));
        if to == 0 { return self.path(p).map(|p| p.0).into_iter().collect() }
        let mut one = Place { steps: p.steps.clone(), ..Place::new(p.root, vec![]) };
        let last = one.steps.pop();
        // For so many, look at all of the array.
        if to - from > 256 { return self.path(&one).map(|p| p.0).into_iter().collect() }
        one.steps.extend(last);
        let last = one.steps.len() - 1;
        (from..to).filter_map(|i| { one.steps[last] = i; self.path(&one).map(|p| p.0) }).collect()
    }

    /// Require the place to have a value.
    fn need(&mut self, p: &Place, at: (u32, u32)) {
        if self.dead { return }
        for path in self.paths(p) { self.events.push(Event::Need(path, at)) }
    }

    /// Note a use of a place, or check it against the borrows on the stack.
    fn access(&mut self, how: Access, p: &Place, at: (u32, u32)) {
        if !self.full {
            self.clash |= !self.dead && self.borrows.iter().any(|b| match b.kind {
                Kind::Mut => true,
                Kind::Shared | Kind::Waiting | Kind::Shallow => how != Access::Read,
            } && overlap(&b.place, p));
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
        let (mut through, mut shared, mut t) = (false, false, self.tt.vars.settle(d.ty));
        for &s in &p.steps {
            if s != DEREF { t = if s == INDEX { self.tt.get(t).map_or(ERR, |d| self.tt.vars.settle(d.elem)) } else { self.part_type(t, s) }; continue }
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

    /// Give the place, of type `t`, a value.
    fn assign(&mut self, p: &Place, at: (u32, u32), value: Val, t: Tv) {
        if self.dead { return }
        self.access(Access::Write, p, at);
        if self.full {
            if p.steps.is_empty() {
                // The old value goes away.
                if p.whole != NO && (p.root as usize) < self.c.decls.len() {
                    let held = self.ending(p.root);
                    for i in 0..held.n { self.event(Event::End(self.l.pool[(held.at + i) as usize], p.root)) }
                }
                self.hand_over(value, p.whole, t, at)
            } else {
                self.uses(value, at);
                self.relate(value, p.val, t, false, at);
                if value != NO && p.val != NO { self.l.joins.push((p.val, value, at)) }
                self.touch(p, at);
            }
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
    // -------------------------------------------- Expressions

    /// Evaluate an expression for its value, which copies or moves a place.
    fn value(&mut self, id: u32) -> Val {
        if self.dead { return NO }
        let v = self.evaluate(id);
        if self.c.never(id, &self.node(id)) { self.end([NONE; 2]) }
        let v = self.shorter(id, v);
        if !self.full || self.dead || self.node(id).kind == K::Call || self.says_of(id).is_empty() || self.constant(id).is_some() { return v }
        let (t, at) = (self.c.ty(id), self.span(id));
        let is = self.said(id, t, v, at);
        // What is done with it later may ask less of it: `Some::<&'static str>("x").unwrap_or(&s)`.
        let new = self.fresh(t, NONE);
        self.defines(new);
        self.uses(v, at);
        self.relate(is, new, t, false, at);
        new
    }
    /// The constant of an `impl` or trait that this node names, if that has lifetimes.
    fn constant(&self, id: u32) -> Option<(SymId, Vec<Tv>)> { self.c.named.iter().find(|n| n.0 == id).map(|n| (n.1, n.2.clone())) }
    /// The types that are written for this node or pattern.
    fn says_of(&self, node: u32) -> Vec<(u32, u32)> {
        if self.says.is_empty() { return vec![] }
        let from = self.says.partition_point(|s| s.0 < node);
        self.says[from..].iter().take_while(|s| s.0 == node).map(|s| (s.1, s.2)).collect()
    }
    /// The value `v` of type `t` has the types that are written for the node. Gives it with the regions of those types.
    fn said(&mut self, node: u32, t: Tv, mut v: Val, at: (u32, u32)) -> Val {
        for (part, i) in self.says_of(node) {
            let (t, of, exact) = match part {
                says::WHOLE => (t, v, false),
                says::AROUND | says::BEHIND => continue,
                _ if node < says::PATTERN && self.node(node).kind == K::Call => continue,
                k => if let Some(a) = self.tt.as_struct(t).map(|s| s.args.get(k as usize).map(|a| self.tt.vars.settle(*a))) {
                    let (_, runs) = self.arguments_in(t, v);
                    let (Some(a), Some(run)) = (a, runs.get(k as usize)) else { self.unknown(at); continue };
                    (a, self.pooled(run), true)
                } else { (self.part_type(t, k), self.part_val(t, k, v), false) },
            };
            let to = self.typed_as(i, t, of, exact, at);
            if to == NO || of == NO { continue }
            let (from, to) = (self.regions_of(of).to_vec(), self.regions_of(to).to_vec());
            let all: Vec<u32> = self.regions_of(v).iter().map(|r| from.iter().position(|f| f == r).and_then(|i| to.get(i)).copied().unwrap_or(*r)).collect();
            v = self.pooled(&all);
        }
        v
    }
    /// The same for the receiver of a built-in method, which is the borrow number `base`.
    fn said_behind(&mut self, id: u32, base: usize) {
        if self.says.is_empty() { return }
        for (_, i) in self.says_of(id).into_iter().filter(|s| s.0 == says::BEHIND) {
            let b = &self.borrows[base];
            let (mut v, mut t, by, at) = (b.val, b.ty, b.by, b.at);
            if by.is_some() { v = v.inner() } else if METHODS[self.node(id).op as usize].takes != Takes::Value && self.tt.is_ref(t) { (v, t) = (v.inner(), self.behind_type(t)) }
            self.typed_as(i, t, v, by == Some(true), at);
        }
    }
    fn evaluate(&mut self, id: u32) -> Val {
        let n = self.node(id);
        let at = (n.start, n.end);
        match n.kind {
            // A `&T` can have turned out to be a `&str` after that, which is a value like any other.
            K::Path if self.full && n.op & PASS_ON != 0 && self.c.ty(id) != REF_STR => {
                let kind = if n.op & PASS_MUT != 0 { Kind::Mut } else { Kind::Shared };
                return self.pass_on(id, kind);
            }
            K::Path | K::Field | K::Index | K::Deref | K::Part => {
                let p = self.find(id, false);
                if p.exclusive && !self.full { self.access(Access::Borrow, &p, at) }
                return self.take(&p, id);
            }
            K::Try => return self.attempt(id, n),
            K::Closure => return self.made_closure(id, n),
            K::Point => { let v = self.value(n.a); return if self.full && !self.dead { self.pointed(id, n, v) } else { NO } }
            K::Object => { let v = self.value(n.a); return if self.full && !self.dead { self.objected(id, n, v) } else { NO } }
            K::Invoke => return self.invoke(id, n),
            K::Match => return self.match_expr(id, n),
            K::Tuple | K::Variant => {
                let t = self.c.ty(id);
                let first = if n.kind == K::Tuple { 0 } else { first_part(self.tt, t, n.c) };
                let parts: Vec<_> = (0..n.b).map(|i| (self.p.extra[(n.a + i) as usize], first + i)).collect();
                return self.collect(t, &parts, at);
            }
            // Only as a condition.
            K::Is => {}
            K::Str | K::Const | K::Table | K::Long if self.full && let Some((sym, env)) = self.constant(id) => return self.called(id, sym, &env, self.borrows.len(), at),
            K::Str | K::Const if self.full && self.c.ty(id) == REF_STR => return EVER,
            // `T::NAME`, whose value is not known yet.
            K::Long if self.full && !self.dead && let Some(c) = self.call_at(id) && self.tt.sigs.function(c.sym).is_some_and(|f| f.is_constant()) => {
                let (sym, env) = (c.sym, c.env.clone());
                return self.called(id, sym, &env, self.borrows.len(), at);
            }
            K::Table | K::Const | K::Number if self.full => {
                let t = self.tt.vars.settle(self.c.ty(id));
                let all = if is_param(t) { self.rigid_run(t) } else { vec![loans::ALWAYS; self.slots(t)] };
                return self.pooled(&all);
            }
            K::Table => {}
            K::Nothing => return self.fresh(self.c.ty(id), NONE),
            K::Err | K::Done | K::Unit | K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Number | K::Long => {}
            // What `get` is given.
            K::Range => for e in [n.a, n.b] { if e != NONE { self.value(e); } },
            K::Ref if self.full => return self.reference(id, n),
            K::Ref if self.leads_somewhere(n.a) => {
                let base = self.borrows.len();
                let place = self.find(id, false);
                self.borrow(place, Kind::Shared, at);
                self.let_go(base);
            }
            K::Ref => { self.value(n.a); }
            K::Not | K::Neg | K::Cast => {
                let r = self.value(n.a);
                self.uses(r, at);
                if n.kind == K::Neg && self.node(n.a).kind != K::Lit && !is_float_ty(self.c.ty(id)) { self.panics() }
            }
            K::Repeat => return self.repeat(id, n, at),
            K::Make if n.op == make::TEXT => { self.look_at(&[n.a], at); self.panics() }
            K::Make => {
                let v = if n.a != NONE { self.value(n.a) } else { NO };
                let (t, from) = (self.c.ty(id), if n.a != NONE && self.is_ref(n.a) { v.inner() } else { v });
                let r = if self.dead { NO } else { self.fresh(t, NONE) };
                if n.op == make::ARRAY { self.uses(v, at); self.hand_over(from, r, t, at) } else { self.defines(r) }
                self.panics();
                return r;
            }
            K::Exit => { if n.a != NONE { self.value(n.a); } self.stop() }
            K::Raw if n.op == special::PTR_EQ => {
                for i in n.b..n.b + n.c { self.look_at(&[self.p.extra[i as usize]], at) }
                self.panics();
            }
            K::Raw if matches!(n.op, special::PTR_CAST | special::PTR_REF) => {
                let a = self.p.extra[n.b as usize];
                let v = self.value(a);
                if !self.full || self.dead { return NO }
                let t = self.c.ty(id);
                let r = self.fresh(t, NONE);
                self.defines(r);
                self.uses(v, at);
                if n.op == special::PTR_REF {
                    // Raw pointers have no loan of their own. Lifetimes in
                    // the pointee still constrain reads and writes.
                    let inner = self.behind_type(t);
                    self.relate(v, r.inner(), inner, self.tt.kind(t) == Some(crate::types::Kind::RefMut), at);
                } else if r != NO && self.is_ref(a) {
                    // `as` between pointers, or from a number, says nothing about lifetimes.
                    self.relate(v.inner(), r, t, false, at);
                }
                return r
            }
            K::Raw if n.op == special::ON_PANIC => { let all = self.p.extra[n.b as usize..][..n.c as usize].to_vec(); self.look_at(&all, at) }
            K::Raw if matches!(n.op, crate::parse::special::ADDRESS | crate::parse::special::EXTENT) => self.look_at(&[self.p.extra[n.b as usize]], at),
            K::Raw => { for i in n.b..n.b + n.c { self.value(self.p.extra[i as usize]); } self.panics() }
            K::Bin => {
                // Comparing references borrows them.
                let borrows = |f: &Self, n: Node| n.op >= CMP && f.is_ref(n.a);
                if borrows(self, n) { self.look_at(&[n.a, n.b], at); self.panics(); return NO }
                let mut spine = vec![];
                let mut left = id;
                while self.node(left).kind == K::Bin && !borrows(self, self.node(left)) { spine.push(left); left = self.node(left).a }
                let mut l = self.value(left);
                for m in spine.into_iter().rev() {
                    // The quick walk does not see that the left side stays borrowed.
                    let [a, b] = [self.node(m).a, self.node(m).b];
                    self.clash |= !self.full && self.is_ref(a) && !self.is_quiet(b);
                    let r = self.value(self.node(m).b);
                    self.uses(std::mem::replace(&mut l, NO), at);
                    self.uses(r, at);
                    if self.checks(m) { self.panics() }
                }
            }
            K::Concat => {
                let mut spine = vec![];
                let mut left = id;
                while self.node(left).kind == K::Concat { spine.push(left); left = self.node(left).a }
                self.value(left);
                for m in spine.into_iter().rev() { self.look_at(&[self.node(m).b], at); self.panics() }
            }
            K::Same => {
                let base = self.borrows.len();
                self.look_on(&[n.a, n.b]);
                self.asks(&[n.a, n.b], &[Known::PartialEq, Known::PartialOrd]);
                self.compared([n.a, n.b], n.op >= CMP + 2);
                self.release(base, NO, at);
                self.panics();
            }
            K::AssertCmp => {
                let base = self.borrows.len();
                if let Some(&(_, call)) = self.c.asserts.iter().find(|a| a.0 == id) {
                    let call = (call, self.node(call));
                    self.operands(call.1, &[]);
                    if self.full && !self.dead && let Some((sym, env)) = self.callee(call.0, call.1) { self.called(call.0, sym, &env, base, at); }
                } else { self.look_on(&[n.a, n.b]); self.asks(&[n.a, n.b], &[Known::PartialEq, Known::Debug]); self.compared([n.a, n.b], false) }
                self.use_from(base, at);
                self.panics();
                self.unless(n.c, base, at);
                self.let_go(base);
            }
            K::Print => {
                let args = n.a as usize..(n.a + n.b) as usize;
                let p = self.p;
                if n.op == print::ARGS { return self.arguments_of(n, self.c.ty(id), at) }
                let base = self.borrows.len();
                self.look_on(&p.extra[args]);
                self.printed(n);
                self.release(base, NO, at);
                if n.op == print::PANIC { self.stop() } else { self.panics() }
            }
            K::And | K::Or => {
                let join = self.label();
                self.condition(id, join, join);
                self.place(join);
            }
            K::Struct => {
                let parts: Vec<_> = (0..n.b as usize).map(|i| n.a as usize + NAME + i * 4).map(|at| (self.p.extra[at + 3], self.p.extra[at + 2])).collect();
                return self.collect_with(self.c.ty(id), &parts, n, at);
            }
            K::Array => {
                let parts: Vec<_> = (n.a..n.a + n.b).map(|i| (self.p.extra[i as usize], NONE)).collect();
                return self.collect(self.c.ty(id), &parts, at);
            }
            K::Call => {
                let base = self.borrows.len();
                return self.arguments(id, n, base);
            }
            K::Method => return self.method(id, n),
            K::Assign => {
                let t = self.c.ty(n.a);
                let r = self.value(n.b);
                let base = self.borrows.len();
                if self.full { self.operand(r, t, at) }
                let p = self.find(n.a, true);
                self.let_go(base);
                if self.c.tys[n.a as usize] != ERR { self.assign(&p, at, r, t) }
                // The old value goes away.
                if self.full && self.must_free(t) { self.panics() }
            }
            K::AssignOp if self.c.ty(n.a) == STRING => {
                let base = self.borrows.len();
                let place = self.find(n.a, true);
                self.borrow(place, Kind::Waiting, self.span(n.a));
                self.look_on(&[n.b]);
                self.release(base, NO, at);
                self.panics();
            }
            K::AssignOp if n.c != 0 => {
                let base = self.borrows.len();
                let place = self.find(n.a, true);
                self.borrow(place, Kind::Waiting, self.span(n.a));
                if self.tt.is_ref(self.c.ty(n.b)) { self.look_on(&[n.b]) } else { let r = self.value(n.b); self.uses(r, at) }
                self.release(base, NO, at);
                self.panics();
            }
            K::AssignOp => {
                let r = self.value(n.b);
                let p = self.find(n.a, true);
                self.need(&p, self.span(n.a));
                self.uses(r, at);
                if self.checks(id) { self.panics() }
                if self.c.tys[n.a as usize] != ERR { self.assign(&p, at, NO, UNIT) }
            }
            K::Block => {
                let outer = self.scope.len();
                for i in n.a..n.a + n.b {
                    let s = self.p.extra[i as usize];
                    let base = self.scope.len();
                    match self.node(s).kind { K::Let => self.let_stmt(s), K::Bind => self.unpack(s), _ => { self.value(s); self.unwind(base) } }
                }
                let r = if n.c != NONE { self.value(n.c) } else { NO };
                self.unwind(outer);
                return r;
            }
            K::Let | K::Bind => {}
            K::If => return self.if_expr(id, n),
            K::While => {
                let (head, body, exit) = (self.label(), self.label(), self.label());
                self.jump(head);
                self.place(head);
                self.panics();
                let base = self.scope.len();
                let no = self.label();
                let turn = Turn { head, exit, scope: base, lets: self.lets.len(), value: NO, ty: UNIT };
                self.loops.push(turn);
                self.condition(n.a, body, no);
                self.loops.pop();
                self.place(no);
                self.kill(base);
                self.jump(exit);
                self.place(body);
                self.turn(n.b, turn);
            }
            K::Loop => {
                let (head, exit) = (self.label(), self.label());
                let value = self.fresh(self.c.ty(id), NONE);
                self.jump(head);
                self.place(head);
                if n.op != BLOCK { self.panics() }
                self.turn(n.a, Turn { head, exit, scope: self.scope.len(), lets: self.lets.len(), value, ty: self.c.ty(id) });
                if !self.dead { return value }
            }
            K::For => self.for_loop(n),
            K::Break | K::Continue | K::Return => self.go(id, n),
            K::Assert => {
                let (ok, bad) = (self.label(), self.label());
                self.condition(n.a, ok, bad);
                self.place(bad);
                let base = self.scope.len();
                if n.b != NONE { self.value(n.b); }
                self.stop();
                self.scope.truncate(base);
                self.place(ok);
            }
            K::Panic => self.stop(),
        }
        NO
    }

    /// `&x`, whose value is kept.
    fn reference(&mut self, id: u32, n: Node) -> Val {
        let kind = if n.op & PASS_MUT != 0 { Kind::Mut } else { Kind::Shared };
        let at = (n.start, n.end);
        let p = self.find(n.a, kind == Kind::Mut);
        if n.op & (LASTS | FOREVER) != 0 && p.root != NONE && let Some(i) = self.scope.iter().position(|r| *r == p.root) && p.root as usize >= self.c.decls.len() {
            let temp = self.scope.remove(i);
            if n.op & LASTS != 0 && let Some(l) = self.lets.last_mut() { l.1.push(temp) }
        }
        if self.dead { return NO }
        if n.op & FOREVER != 0 && p.root != NONE && p.root as usize >= self.c.decls.len() && self.tt.holds_cell(&self.tt.vars, self.c.ty(whole_of(self.p, n.a))) {
            self.diags.push(diag("mutable-constant", at.0, at.1, "a constant cannot hold a reference to a `Cell` or `RefCell` that is made here, as all who use it would share that".into()));
        }
        let r = self.fresh(self.c.ty(id), NONE);
        if r == NO { return NO }
        self.need(&p, at);
        // Nothing is kept anywhere for `&[]`, so that may even be returned.
        if let Node { kind: K::Array, b: 0, op, .. } = self.node(n.a) && op != VEC { self.defines(r); return r }
        if kind == Kind::Mut { self.writable(&p, at) }
        self.access(if kind == Kind::Mut { Access::Borrow } else { Access::Read }, &p, at);
        self.lend(&p, kind, at, r);
        r
    }
    /// `r` is a new reference to a place. Gives the number of its loan, or NONE if there is nothing
    /// to look after.
    fn lend(&mut self, p: &Place, kind: Kind, at: (u32, u32), r: Val) -> u32 {
        if self.dead || r == NO { return NONE }
        self.defines(r);
        let to = self.regions_of(r)[0];
        for v in &p.via { self.l.flow(*v, to, at) }
        for (a, b) in self.regions_of(p.val).to_vec().into_iter().zip(self.regions_of(r.inner()).to_vec()) { if self.l.is_quiet(a) { self.l.hush(b) } }
        self.relate(p.val, r.inner(), p.ty, !matches!(kind, Kind::Shared | Kind::Shallow), at);
        let mut loan = NONE;
        if p.root != NONE && !p.shared {
            // The condition of an arm has only a `&` of a `&mut` that the pattern binds.
            let looks = self.guarded.contains(&p.root) && self.tt.kind(self.tt.vars.settle(self.c.decls[p.root as usize].ty)) == Some(crate::types::Kind::RefMut);
            loan = if looks { self.l.loan(to, &Place { within: Some((ERR, u32::MAX)), ..p.clone() }, kind, at) } else { self.l.loan(to, p, kind, at) };
            self.event(Event::Issue(loan));
        }
        self.touch(p, at);
        loan
    }
    /// Pass on a reference that is a variable: borrow what it leads to again.
    fn pass_on(&mut self, id: u32, kind: Kind) -> Val {
        let at = self.span(id);
        let place = self.behind(id, false);
        let base = self.borrows.len();
        self.borrow(place, kind, at);
        self.borrows.drain(base..).next().map_or(NO, |b| b.val)
    }

    /// `break`, `continue` or `return`.
    fn go(&mut self, id: u32, n: Node) {
        let at = self.span(if n.a != NONE && n.kind != K::Continue { n.a } else { id });
        if n.kind == K::Return {
            let r = if n.a != NONE { self.value(n.a) } else { NO };
            return self.leave(r, at);
        }
        let Some(&Turn { head, exit, scope, lets, value, ty }) = self.loops.iter().rev().nth(n.b as usize) else { return self.end([NONE; 2]) };
        if n.kind == K::Break && n.a != NONE {
            self.one_of(n.a, value, ty);
        }
        self.kill_early(scope, lets);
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
        self.use_from(base, at);
        self.stop();
        self.scope.truncate(scope);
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
        self.panics();
        // Every turn gives the variables a new value.
        let named = [n.flags & WILD == 0, self.p.extra[at + 4] != NONE && self.p.extra[at + 7] & FIRST_WILD == 0];
        let decls = [(2, named[0]), (6, named[1])].map(|(i, named)| if named { self.p.extra[at + i] } else { NONE });
        if let Some(h) = over && decls[0] != NONE && self.full && !self.dead && self.held[decls[0] as usize] != NO {
            let d = decls[0] as usize;
            let (to, t) = (self.held[d], self.tt.vars.settle(self.c.decls[d].ty));
            self.defines(to);
            // A reference to an element has the lifetimes of one to them all.
            if let Some(mut from) = self.borrows.get(base).map(|b| b.val) {
                // `&x` takes what the element refers to by itself.
                if self.p.extra[at + 7] & BY_COPY != 0 { from = from.sub(1, from.n.saturating_sub(1) as usize) }
                self.relate(from, to, t, false, self.span(h.of))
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
        self.turn(n.c, Turn { head, exit, scope, lets: self.lets.len(), value: NO, ty: UNIT });
        // What is left of it goes away.
        if let Some(i) = self.pending.iter().find(|p| p.0 as usize >= base).and_then(|p| self.scope.iter().rposition(|x| *x == p.1)) { self.unwind(i) }
        self.let_go(base);
    }
    /// What a loop goes over is evaluated, and stays borrowed for the whole loop. The first
    /// on the stack is what the items come from.
    fn head(&mut self, h: crate::check::Head) {
        let at = self.span(h.of);
        let base = self.borrows.len();
        match h.over {
            Over::Range => { let r = self.node(h.of); self.value(r.a); self.value(r.b); }
            Over::Elements(By::Value) => {
                let (v, ty) = (self.value(h.of), self.c.ty(h.of));
                // The `drop` of the iterator of an array counts as one that looks at the elements.
                if self.tt.kind(ty) == Some(crate::types::Kind::Array) { self.held_operand(v, ty, at) } else { self.operand(v, ty, at) }
            }
            Over::Elements(by) if self.full => {
                let place = self.behind(h.of, by == By::RefMut);
                // The reference itself is used up, but not what it refers to.
                let used = if h.taken && !self.dead && self.is_place(h.of) { Some(Place { steps: place.steps[..place.steps.len() - 1].to_vec(), ..place.clone() }) } else { None };
                let used = used.filter(|u| self.may_go(u, self.c.ty(h.of), at, false) || {
                    // Afterwards, a closure keeps just what this refers to, and nothing shows that.
                    if let Some(w) = self.within.as_mut().filter(|w| w.record) { w.stuck = self.diags.pop() }
                    false
                });
                if let Some(used) = &used { self.access(Access::Move, used, at) }
                self.borrow(place, if by == By::RefMut { Kind::Mut } else { Kind::Shared }, at);
                if let Some(used) = used {
                    let paths = self.paths(&used);
                    if !paths.is_empty() { self.moves.push((used.root, at, false)) }
                    self.events.extend(paths.into_iter().map(Event::Move));
                }
            }
            Over::Elements(By::RefMut) if self.leads_somewhere(h.of) => {
                let place = self.behind(h.of, true);
                self.borrow(place, Kind::Mut, at);
            }
            _ => self.go_over(h.of),
        }
        for b in &self.borrows[base..] { for r in self.l.pool[b.val.at as usize..][..b.val.n as usize].to_vec() { if r != ALWAYS && b.by.is_some() { self.l.owned_by(r, LOOP) } } }
        if let Over::Split(pattern) = h.over { self.go_over(pattern) }
        if h.step != NONE { self.value(h.step); }
    }

    /// Something that a loop looks at: a copy, or the thing itself.
    fn go_over(&mut self, id: u32) {
        let t = self.c.ty(id);
        if self.full && t != CHAR {
            let place = self.behind(id, false);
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
    fn take(&mut self, p: &Place, id: u32) -> Val {
        if self.dead { return NO }
        self.take_at(p, self.c.ty(id), self.span(id), self.node(id).kind != K::Deref)
    }
    /// The same for a value of type `t`. `fix`: `.clone()` can be written after it.
    fn take_at(&mut self, p: &Place, t: Tv, at: (u32, u32), fix: bool) -> Val {
        if self.tt.is_copy(&self.tt.vars, t) { return self.copy(p, t, at) }
        if !self.may_go(p, t, at, fix) { return NO }
        self.access(Access::Move, p, at);
        self.need(p, at);
        let paths = self.paths(p);
        if !paths.is_empty() {
            self.events.extend(paths.into_iter().map(Event::Move));
            self.moves.push((p.root, at, self.tt.is_clone(&self.tt.vars, t)));
        }
        if !self.full { return NO }
        let r = self.fresh(t, NONE);
        self.hand_over(p.val, r, t, at);
        self.touch(p, at);
        if p.steps.is_empty() && p.val != NO && self.ends_late(t) { self.empty(p.root) }
        r
    }
    /// Can a value of type `t` be moved out of this place? If not, it reports why.
    fn may_go(&mut self, p: &Place, t: Tv, at: (u32, u32), fix: bool) -> bool {
        let shown = || format!("`{}` does not derive `Copy`", self.tt.show(&self.tt.vars, t));
        if let Some(s) = p.steps.iter().copied().find(|&s| s >= DEREF).or((p.exclusive || p.frozen).then_some(DEREF)) {
            let (code, from) = if s == DEREF { ("move-out-of-reference", "a reference") } else { ("move-out-of-array", "an array or vector") };
            let m = format!("this would move a value out of {from}, because {}; borrow it with `&`, or use `.clone()`", shown());
            let fix = (fix && self.tt.is_clone(&self.tt.vars, t)).then(|| insert(at.1, ".clone()", "make a value of its own"));
            self.diags.push(diag_fix(code, at.0, at.1, m, fix));
            return false;
        }
        if let Some((whole, _)) = p.within {
            let m = format!("this would move a part out of a `{}`, whose `drop` needs all of it; borrow it with `&`, or use `.clone()` or `std::mem::take`", self.tt.show(&self.tt.vars, whole));
            let fix = (fix && self.tt.is_clone(&self.tt.vars, t)).then(|| insert(at.1, ".clone()", "make a value of its own"));
            self.diags.push(diag_fix("move-out-of-drop", at.0, at.1, m, fix));
            return false;
        }
        if self.guarded.contains(&p.root) {
            let m = "what a pattern binds can only be looked at in the condition after it, not moved; borrow it with `&`, or use `.clone()`";
            self.diags.push(diag("move-in-guard", at.0, at.1, m.into()));
            return false;
        }
        true
    }

    /// The last two that `look_on` has borrowed are compared.
    fn compared(&mut self, ids: [u32; 2], order: bool) {
        let types = ids.map(|i| self.c.ty(i));
        if !self.full || self.dead || types.iter().any(|t| self.slots(*t) == 0) { return }
        let first = self.borrows.len() - 2;
        let runs = [0, 1].map(|i| {
            let run = self.regions_of(self.borrows[first + i].val).to_vec();
            run[run.len().saturating_sub(self.slots(types[i]))..].iter().copied().zip(self.ways_in(types[i]).into_iter().map(|w| w != Way::Along)).collect::<Vec<_>>()
        });
        self.alike(types, [&runs[0], &runs[1]], order, self.borrows[first + 1].at);
    }
    /// What `by_hand` says of the last that `look_on` has borrowed.
    fn asks(&mut self, ids: &[u32], known: &[Known]) {
        if !self.full || self.dead || !self.tt.custom_for_some() { return }
        for (id, i) in ids.iter().zip(self.borrows.len() - ids.len()..) {
            let (t, val, at) = (self.c.ty(*id), self.borrows[i].val, self.borrows[i].at);
            let run = self.regions_of(val).to_vec();
            self.by_hand(t, &mut &run[run.len().saturating_sub(self.slots(t))..], known, at, 0);
        }
    }
    /// Operands that are only borrowed, all of them until the last is evaluated.
    fn look_at(&mut self, ids: &[u32], at: (u32, u32)) {
        let base = self.borrows.len();
        self.look_on(ids);
        self.asks(ids, &[Known::Debug, Known::Display]);
        self.release(base, NO, at);
    }
    /// The arguments of the text `n`, which `look_on` has borrowed, are asked for what writes them.
    fn printed(&mut self, n: Node) {
        let p = self.p;
        self.asks(&p.extra[n.a as usize..(n.a + n.b) as usize], &[Known::Debug, Known::Display]);
        if !self.full || self.dead { return }
        for i in n.a + n.b..n.a + n.b + n.c {
            let piece = p.extra[i as usize];
            if piece & PIECE != 0 { continue }
            let (k, Spec { radix, debug, .. }) = (piece & ((1 << SPEC) - 1), p.specs[(piece >> SPEC) as usize]);
            let mut t = self.tt.vars.settle(self.c.ty(p.extra[(n.a + k) as usize]));
            if radix == 0 || debug || t < STRUCT { continue }
            let of = &self.borrows[self.borrows.len() - (n.b - k) as usize];
            let (all, at) = (self.regions_of(of.val).to_vec(), of.at);
            let mut run = &all[all.len().saturating_sub(self.slots(t))..];
            while self.tt.is_ref(t) { (t, run) = (self.tt.vars.settle(self.behind_type(t)), run.get(1..).unwrap_or(&[])) }
            let Some((of, _)) = crate::instance::std_item(crate::check::radix_trait(radix)) else { continue };
            if t >= STRUCT { self.proven(&crate::traits::Trait { of, args: vec![t] }, &[run.to_vec()], at, 0); }
        }
    }
    /// What `write!` hands on, of type `t`: something that leads to all of these.
    /// The list of them is in a temporary value.
    fn arguments_of(&mut self, n: Node, t: Tv, at: (u32, u32)) -> Val {
        let base = self.borrows.len();
        let p = self.p;
        self.look_on(&p.extra[n.a as usize..(n.a + n.b) as usize]);
        self.printed(n);
        // The quick walk sees them until the call around this one.
        if !self.full || self.dead { return NO }
        let r = self.fresh(t, NONE);
        self.defines(r);
        let to = self.regions_of(r)[0];
        for i in base..self.borrows.len() {
            let val = self.borrows[i].val;
            for from in self.regions_of(val).to_vec() { if !self.l.is_quiet(from) { self.l.flow(from, to, at) } }
        }
        self.use_from(base, at);
        self.let_go(base);
        // What leads to the arguments is itself a list in a temporary value.
        if self.has_list(n) {
            let list = Place::new(self.temporary(UNIT), vec![]);
            let lent = self.regions_for(1, NONE);
            self.lend(&list, Kind::Shared, at, lent);
            let from = self.regions_of(lent)[0];
            self.l.flow(from, to, at);
        }
        r
    }
    /// Is something written that rustc does not make a part of the text itself? It does that with whole numbers and texts
    /// that stand there, if they are written plainly.
    fn has_list(&self, n: Node) -> bool {
        let (args, pieces) = self.p.extra[n.a as usize..][..(n.b + n.c) as usize].split_at(n.b as usize);
        pieces.iter().filter(|p| **p & PIECE == 0).any(|p| {
            let mut arg = self.node(args[(p & ((1 << SPEC) - 1)) as usize]);
            while arg.kind == K::Ref { arg = self.node(arg.a) }
            let known = match arg.kind { K::Lit | K::Str => arg.flags & NEGLIT == 0, _ => false };
            !known || !self.p.specs[(p >> SPEC) as usize].is_plain()
        })
    }
    /// The same, but the borrows stay.
    fn look_on(&mut self, ids: &[u32]) {
        for &id in ids {
            let at = self.span(id);
            if self.full {
                let val = if self.is_place(id) || self.node(id).kind == K::Part {
                    let place = self.find(id, false);
                    // What is there may itself be a reference.
                    let r = self.regions_for(1 + place.val.n as usize, NONE);
                    self.need(&place, at);
                    self.access(Access::Read, &place, at);
                    self.lend(&place, Kind::Shared, at, r);
                    if self.has_mut_dyn(place.ty) { self.relate(r.inner(), place.val, place.ty, false, at) }
                    r
                } else { self.value(id) };
                let made = !self.is_place(id) && self.node(id).kind != K::Part;
                if made { self.operand(val, self.c.ty(id), at) } else { self.borrows.push(Borrow::value(val, ERR, at)) }
                continue;
            }
            if !self.leads_somewhere(id) { self.value(id); continue }
            let place = self.find(id, false);
            self.borrow(place, Kind::Shared, at);
        }
    }

    /// Surely changes nothing.
    fn is_quiet(&self, mut id: u32) -> bool {
        loop {
            let n = self.node(id);
            match n.kind { K::Ref if n.op & PASS_MUT != 0 => return false, K::Ref | K::Deref | K::Field | K::Not | K::Neg => id = n.a, k => return matches!(k, K::Path | K::Lit | K::Float) }
        }
    }
    fn borrow(&mut self, place: Place, kind: Kind, at: (u32, u32)) {
        let look = matches!(kind, Kind::Shared | Kind::Shallow);
        let kind = match kind { Kind::Waiting if place.called.is_some() => Kind::Mut, Kind::Shared if place.exclusive && !self.full => Kind::Mut, k => k };
        if kind != Kind::Shallow { self.need(&place, at) }
        // What is only looked at through a `&mut` in it has been checked there.
        if !look { self.writable(&place, at) }
        let (mut val, mut loan) = (NO, NONE);
        if self.full {
            if kind != Kind::Shallow {
                self.note(match kind { Kind::Shared => How::Read, Kind::Waiting => How::Reserve, Kind::Mut => How::Take, Kind::Shallow => unreachable!() }, &place, at);
            }
            val = self.regions_for(1 + place.val.n as usize, NONE);
            loan = self.lend(&place, kind, at, val);
        } else if kind != Kind::Shallow {
            self.access(if kind == Kind::Shared { Access::Read } else { Access::Borrow }, &place, at);
        }
        let ty = place.ty;
        self.borrows.push(Borrow { place, kind, val, ty, by: Some(!look), loan, at });
    }

    fn method(&mut self, id: u32, n: Node) -> Val {
        let base = self.borrows.len();
        let (at, builtin) = (self.span(n.a), n.op < method::BY_VALUE);
        let of = self.behind_type(self.c.ty(n.a));
        let whole = self.tt.is_compound(of);
        // The quick walk does not see what is borrowed for longer than its own expression.
        self.clash |= !self.full && builtin && (of != REF_STR && self.tt.holds(&self.tt.vars, of) || whole && self.tt.holds(&self.tt.vars, self.c.ty(id)));
        let takes = if builtin { METHODS[n.op as usize].takes } else {
            match n.op { method::BY_REF => Takes::Look, method::BY_MUT => Takes::Change, _ => Takes::Value }
        };
        match takes {
            Takes::Look if n.op == method::CLONE => {
                let place = self.behind(n.a, false);
                // A copy of the `&str`.
                if place.ty == STR { return place.whole }
                self.borrow(place, Kind::Shared, at);
            }
            Takes::Look => { let place = self.behind(n.a, false); self.borrow(place, Kind::Shared, at) }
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
                let (mut val, ty) = (NO, place.ty);
                if self.tt.is_copy(&self.tt.vars, ty) { val = self.copy(&place, ty, at) } else {
                    let more = if whole { "; use `.as_ref()`, `.as_mut()` or `.take()` first" } else { "" };
                    let m = format!("this method takes `self` by value, which would move it out of a reference{more}");
                    self.diags.push(diag("move-out-of-reference", at.0, at.1, m));
                }
                self.borrows.push(Borrow::value(val, ty, at));
            }
            Takes::Value => { let v = self.value(n.a); self.operand(v, self.c.ty(n.a), at) }
        }
        self.arguments(id, n, base)
    }

    /// The function of the program that a Call or Method calls.
    fn callee(&self, id: u32, n: Node) -> Option<(SymId, Vec<Tv>)> {
        if let Some(c) = self.call_at(id) { return Some((c.sym, c.env.clone())) }
        let sym = match n.kind { K::Call => n.a, _ if n.op >= method::BY_VALUE => self.p.extra[n.b as usize - 1], _ => return None };
        Some((SymId(sym), vec![]))
    }

    /// The arguments of a call. `params`: their types as they are declared, if they are.
    fn operands(&mut self, n: Node, params: &[Type]) {
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            let arg = self.node(a);
            let at = (arg.start, arg.end);
            if self.within.as_ref().is_some_and(|w| w.record) && matches!(params.get(i as usize), Some(Type::Ref(..))) && self.is_place(a) && (self.is_ref(a) || self.c.ty(a) == REF_STR) {
                // It is borrowed again.
                let p = self.behind(a, false);
                self.access(Access::Read, &p, at);
                self.borrows.push(Borrow::value(p.whole, self.c.ty(a), at));
                continue;
            }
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
                if let Some(v) = self.borrows.last().map(|b| b.val) { let v = self.shorter(a, v); self.borrows.last_mut().unwrap().val = v }
            } else if self.full && i == 0 && arg.kind == K::Ref && arg.op & (LENT | PASS_MUT) == LENT | PASS_MUT {
                // The receiver of a method, and what `+=` changes.
                let place = self.find(arg.a, true);
                let kind = if arg.op & PASS_SLICE != 0 && self.tt.kind(place.ty) != Some(crate::types::Kind::Slice) { Kind::Mut } else { Kind::Waiting };
                self.borrow(place, kind, at);
            } else if self.full {
                let val = self.value(a);
                self.operand(val, self.c.ty(a), at);
            } else if self.refers(a) && self.leads_somewhere(a) {
                let place = self.find(a, false);
                self.borrow(place, Kind::Shared, at);
            } else {
                self.value(a);
            }
        }
    }
    /// The arguments of a call, and the call. Borrows from `base` on are for it.
    fn arguments(&mut self, id: u32, n: Node, base: usize) -> Val {
        // ptr::eq converts each operand to a raw pointer before evaluating
        // the next. Its body only compares the two addresses and metadata.
        if n.kind == K::Call && self.call_at(id).is_some_and(|c| { let sym = c.sym; crate::instance::is_std(sym) && self.tt.sigs.name(sym) == "ptr_eq" }) {
            for i in 0..n.c {
                let a = self.p.extra[(n.b + i) as usize];
                self.operands(Node { b: n.b + i, c: 1, ..n }, &[]);
                self.release(base, NO, self.span(a));
            }
            return NO;
        }
        let params = if self.within.is_some() { self.callee(id, n).and_then(|c| match self.tt.sigs.signature(c.0) { Some(Sig::Fn(f)) => Some(&f.params[..]), _ => None }) } else { None };
        self.operands(n, params.map_or(&[], |p| if n.kind == K::Method { &p[p.len().min(1)..] } else { p }));
        let mut result = NO;
        if self.full && !self.dead {
            let (t, at) = (self.c.ty(id), self.span(id));
            if n.kind == K::Method { self.said_behind(id, base) }
            let from = if let Some((sym, env)) = self.callee(id, n) { self.called(id, sym, &env, base, at) } else if n.kind == K::Method { self.built_in(n, base) } else { NO };
            if from != NO { result = self.fresh(t, NONE) }
            self.relate(from, result, t, false, at);
        }
        self.release(base, result, self.span(id));
        self.panics();
        result
    }
    /// Is there a check in this operator, with whole numbers, that can fail in rustc without `-O`?
    fn checks(&self, id: u32) -> bool {
        let n = self.node(id);
        // Not `&`, `|` and `^`.
        n.op < CMP && !matches!(n.op, 5..=7) && !is_float_ty(self.c.ty(n.a))
    }

    /// The arguments from `base` on become the parameters of a function. Gives its result.
    fn called(&mut self, id: u32, sym: SymId, env: &[Tv], base: usize, at: (u32, u32)) -> Val {
        let Some(Sig::Fn(f)) = self.tt.sigs.signature(sym) else { self.unknown(at); return NO };
        let g = f.generics.as_deref();
        let named: Vec<u32> = (0..g.map_or(0, |g| g.lives.len())).map(|_| self.l.region(NONE)).collect();
        let types: Vec<Vec<u32>> = env.iter().map(|t| self.new_run(*t)).collect();
        for (t, run) in env.iter().zip(&types) { self.tie(*t, run, at) }
        let names = Names { of: sym, env, named: &named, types: &types, calls: false, own: false, anon: Anon::New, sound: true, at, hidden: None };
        self.outlive(g, names);
        if !self.says.is_empty() {
            for (part, i) in self.says_of(id) {
                let (t, run) = match part {
                    says::WHOLE => continue,
                    says::AROUND => {
                        let Some(this) = g.and_then(|g| g.around.as_ref()).map(|a| &a.this) else { continue };
                        let mut run = vec![];
                        self.annotate(this, ERR, names, &mut run);
                        (self.in_place(this, names), run)
                    }
                    k => (self.tt.vars.settle(env[k as usize]), types[k as usize].clone()),
                };
                let v = self.pooled(&run);
                self.typed_as(i, t, v, true, at);
            }
        }
        if types.iter().any(|t| !t.is_empty()) || g.is_some_and(|g| !g.is_quiet()) { self.call_bounds(sym, g, names) }
        // For a function that does not say it, `elided` would ask for the names in its frame.
        let elided = self.tt.inside(sym, vec![], |tt| tt.elided(f)).ok();
        let hides = g.is_some_and(|g| !g.opaque.is_empty());
        let mut result = ALWAYS;
        let mut taken = vec![];
        let outer = std::mem::replace(&mut self.left_out, hides.then(Vec::new));
        for (i, p) in f.params.iter().enumerate() {
            let mut out = vec![];
            let mut anon = Anon::New;
            if let Some((e, l)) = elided && e == i {
                if l == ANON { let r = self.l.region(NONE); anon = Anon::Is(r); result = r } else { result = self.life(l, &named) }
            }
            self.annotate(p, ERR, Names { anon, ..names }, &mut out);
            taken.extend(&out);
            let to = self.pooled(&out);
            if let Some(b) = self.borrows.get(base + i) {
                let (val, ty, by, at) = (b.val, b.ty, b.by, b.at);
                self.become_param(val, ty, by, to, at);
            }
        }
        let (mut out, left_out) = (vec![], std::mem::replace(&mut self.left_out, outer).unwrap_or_default());
        if hides && left_out.len() != self.tt.inside(sym, env.to_vec(), |tt| tt.left_out(&f.params)) { self.unknown(at); return NO }
        self.annotate(&f.ret, ERR, Names { anon: Anon::Is(result), hidden: Some(&left_out), ..names }, &mut out);
        if self.within.is_some() { self.itself(id, taken.iter().chain(&out).copied().collect(), at) }
        let out = self.pooled(&out);
        self.said(id, self.c.ty(id), out, at)
    }
    fn become_param(&mut self, val: Val, ty: Tv, by: Option<bool>, to: Val, at: (u32, u32)) {
        let Some(mutable) = by else { return self.relate(val, to, ty, false, at) };
        let (Some(&a), Some(&b)) = (self.regions_of(val).first(), self.regions_of(to).first()) else { return self.involved(at) };
        self.l.flow(a, b, at);
        self.relate(val.inner(), to.inner(), ty, mutable, at);
    }

    /// A call begins, and with it the borrows from `base` on that waited for that. Then
    /// they end, but for what is in the result.
    fn release(&mut self, base: usize, result: Val, at: (u32, u32)) {
        if self.full {
            for i in base..self.borrows.len() { if self.borrows[i].kind == Kind::Waiting && self.borrows[i].loan != NONE { self.event(Event::Start(self.borrows[i].loan)) } }
            self.defines(result);
            self.use_from(base, at);
        } else if !self.dead {
            for (i, b) in self.borrows.iter().enumerate().skip(base).filter(|b| b.1.kind == Kind::Waiting) {
                self.clash |= self.borrows[i + 1..].iter().any(|o| overlap(&b.place, &o.place));
            }
        }
        self.let_go(base);
    }
    fn use_from(&mut self, base: usize, at: (u32, u32)) { for i in base..self.borrows.len() { self.uses(self.borrows[i].val, at) } }

    fn let_stmt(&mut self, id: u32) {
        let n = self.node(id);
        let base = self.scope.len();
        self.lets.push((base, vec![]));
        if n.flags & WILD != 0 {
            // `_` takes nothing, so a place is only named: it may have been moved, but what
            // its variable has borrowed must still be there.
            // Where a reference is written as its type, it is a new one, and so is a `Box<dyn ..>`.
            let t = self.c.ty(n.b);
            let new = t == REF_STR || self.tt.is_ref(t) || self.tt.owner(t).is_some_and(|o| self.tt.is_object(o.1));
            let v = if self.is_place(n.b) && (n.op == NO_TY || !new) { let p = self.find(n.b, false); self.touch(&p, self.span(n.b)); p.val } else { self.value(n.b) };
            if n.op == BIG_TY { self.typed(self.p.extra[n.a as usize + 3], t, v, self.span(n.b)); }
            self.keep_lasting(base);
            return;
        }
        let (d, t) = (n.c as usize, self.c.decls.get(n.c as usize).map_or(ERR, |d| self.tt.vars.settle(d.ty)));
        let v = if n.b != NONE { self.value(n.b) } else { NO };
        if self.full && !self.dead {
            let at = if n.b != NONE { self.span(n.b) } else { (n.start, n.end) };
            // Its lifetimes are those that are written, if any are.
            if n.op == BIG_TY { let own = self.held[d]; self.held[d] = self.typed(self.p.extra[n.a as usize + 3], t, NO, at); if self.held[d] == NO { self.held[d] = own } }
            if n.b != NONE { self.hand_over(v, self.held[d], t, at) }
        }
        let path = self.path_of[d];
        if path != NONE { self.event(if n.b != NONE { Event::Set(path) } else { Event::Declare(path) }) }
        self.keep_lasting(base);
        if self.full { self.scope.push(n.c) }
    }
    /// The regions of the written type number `i`, which is `t`, for the value `v`.
    fn typed(&mut self, i: u32, t: Tv, v: Val, at: (u32, u32)) -> Val { self.typed_as(i, t, v, false, at) }
    /// `both`: the types are the same, and not only one a part of the other.
    fn typed_as(&mut self, i: u32, t: Tv, v: Val, both: bool, at: (u32, u32)) -> Val {
        if !self.full || self.dead || t < STRUCT || self.slots(t) == 0 { return NO }
        let (p, mut out) = (self.p, vec![]);
        self.written_in(&p.types[i as usize].0, t, Anon::New, true, true, at, &mut out);
        let to = self.pooled(&out);
        if v != NO { self.relate(v, to, t, both, at) }
        to
    }
    /// The regions of a type that is written in the body. `sound`: it must be well formed. `loose`: a `&dyn` does not say how long what is behind it
    /// lasts, as for a parameter of a closure.
    fn written_in(&mut self, w: &Type, t: Tv, anon: Anon, sound: bool, loose: bool, at: (u32, u32), out: &mut Vec<u32>) {
        let (named, env) = (self.lives.clone(), self.tt.frame.env.clone());
        let types: Vec<Vec<u32>> = env.iter().map(|t| if is_param(*t) { self.rigid_run(*t) } else { vec![] }).collect();
        let outer = std::mem::replace(&mut self.in_body, loose);
        self.annotate(w, t, Names { of: self.sym, env: &env, named: &named, types: &types, calls: false, own: false, anon, sound, at, hidden: None }, out);
        self.in_body = outer;
    }
    /// End a `let`: its temporary values go away, but for those that last.
    fn keep_lasting(&mut self, base: usize) {
        self.unwind(base);
        self.scope.extend(self.lets.pop().map_or(vec![], |l| l.1));
    }

    fn if_expr(&mut self, id: u32, mut n: Node) -> Val {
        let t = self.c.ty(id);
        let value = self.fresh(t, NONE);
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
            Some(&(_, m, _)) if self.c.coarse.contains(&m) => diag("unsupported", at.0, at.1, format!("{MORE}; leave `{name}` out of it, or put the part that it uses into a variable before it")),
            Some(&(_, m, _)) if self.tt.is_ref(self.tt.vars.settle(d.ty)) => {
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
    a.root == b.root && a.root != NONE && a.steps.iter().zip(&b.steps).all(|(a, b)| meet(*a, *b))
}
/// May two steps from the same place lead to the same memory?
pub(crate) fn meet(a: u32, b: u32) -> bool {
    let (a, b) = (a.min(b), a.max(b));
    if a == b || a >= DEREF { return a == b }
    // Any element; what a reference leads to is never beside it.
    if b >= DEREF { return b == INDEX }
    let ((x, y), (from, to)) = (ends(a), ends(b));
    match (a >> 28, b >> 28) {
        (0, 0) => false,
        // As few elements as there may be: which of them is that from the end?
        (0, 1) => a >= from - to,
        (0, 2) => a >= from,
        (0, 3) => (from..to).contains(&a),
        (1, 1) => y == to,
        (1, 2) => y > to,
        (3, 3) => x < to && from < y,
        _ => true,
    }
}
