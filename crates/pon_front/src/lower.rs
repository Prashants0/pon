//! A checked tree to IR. Nothing here can fail.
//!
//! IR values cannot cross blocks. So when an operand is followed by another
//! that contains control flow (flag `CF`), it is kept in a local, or evaluated
//! afterwards if that gives the same result.
//!
//! After code that never finishes (`dead`), nothing is emitted until a block
//! that something jumps to begins.
//!
//! A String or vector owns memory while its capacity is not 0, so moving it away
//! stores a 0 there, and freeing it asks. What must be freed when a scope is left
//! is in `drops`; see `own`.
use crate::builtin as method;
use crate::check::{Checked, Head};
use crate::consts::Tree;
use crate::library::{Do, RAW, TABLES, f};
use crate::list::{List, reused};
use crate::parse::*;
use crate::instance::{BOXED, Made, is_std};
use crate::types::*;
use crate::{Helper, Known, Lowered, Sig, Sigs, Type};
use pon_ir::{
    BinOp, Block, BlockId, CFn, CmpOp, FloatOp, Inst, IrFn, Local, Pos, Promise, Slot, SlotId, SymId, Table, Term, Ty, Value,
};

mod choose;
mod flag;
mod holder;
mod known;
mod list;
mod object;
mod own;
mod unwind;
mod table;
mod tag;
mod text;
mod wide;
pub(crate) use wide::guarded_std_int;
use choose::Goal;
use object::Holds;
pub use object::through_table;
use own::{Cuts, Owned, Plan, What};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use text::{How, Shown};

const BIN: [BinOp; 10] = [
    BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem, BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr,
];
const CMPS: [CmpOp; 6] = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
/// In the order of the numbers in `method`.
const FLOATS: [FloatOp; 6] = [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round];

/// A struct or array of at most this many scalars is kept in locals if nothing
/// needs its address, and is filled and compared without a loop.
pub const SHORT: u64 = 16;

/// Stands for the value of `()` and of code that is never reached.
const NO_VALUE: Value = Value(u32::MAX);

/// Where an expression's value goes.
#[derive(Clone, Copy, PartialEq)]
enum To {
    /// Returned by `expr`, usable in the current block.
    Value,
    Nowhere,
    Local(Local),
    /// For structs and arrays: written here.
    Place(Place),
    /// For references and `&str`: where the address goes, and with the flag then the length.
    Ref(Place, bool),
    /// The function returns it.
    Return,
}

/// Where a value is. The numbers are offsets in bytes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    /// It has no scalars, so it is nowhere.
    Zero,
    /// One local for each of its scalars, from this one on.
    Locals(u32),
    Slot(SlotId, u32),
    /// The address is in a local.
    Ptr(Local, u32),
    /// The same, for use in the current block only.
    Val(Value, u32),
}

/// An argument that has been evaluated.
#[derive(Clone, Copy)]
enum Arg {
    /// Nothing to pass.
    None,
    Scalar(Held),
    /// Pass the scalars of a value.
    Scalars(Gift),
    /// Pass the address of a value that the callee then owns.
    Whole(Gift),
    Address(Place),
    /// The address of the first place, which has a copy of the second. Afterwards
    /// the second gets what the call left there.
    Lent(Place, Place, Tv),
    Slice(View),
}

/// A value that is given away as soon as what comes before that is evaluated.
#[derive(Clone, Copy)]
struct Gift {
    at: Place,
    t: Tv,
    /// It is still in its variable, which must then forget it.
    forget: bool,
    /// It is in `drops` until then.
    flight: bool,
    /// Expression moved when `forget` is true, for Box-deref cut tracking.
    moved_id: u32,
}

/// A list or text: where its first element is, and how many there are.
#[derive(Clone, Copy)]
struct View { at: Place, len: Length }
#[derive(Clone, Copy, PartialEq)]
enum Length {
    Known(u64),
    Local(Local),
    /// For use in the current block only.
    Val(Value),
}

/// An operand while later operands are evaluated.
#[derive(Clone, Copy)]
enum Held {
    Now(Value),
    Local(Local),
    /// Evaluate this variable or literal when it is needed.
    Later(u32),
    /// This usize.
    Num(u64),
}

/// A block that may not have been placed yet. While lowering, `BlockId`s in
/// terminators are labels; the end of `lower` replaces them.
type Label = BlockId;
const UNPLACED: u32 = u32::MAX;
const UNUSED: u32 = u32::MAX - 1;

reused!(Place, LoopTo, (Tv, u32), Inst, Block);
/// `base`: what is in `drops` from there on is freed when the loop is left or goes on.
struct LoopTo { exit: Label, next: Label, to: To, base: usize }

/// A block that is placed after all others.
enum Rest {
    Panic(u32, Pos),
    /// Free this, then go on there.
    Free(What, Label),
    Cleanup(What, Label),
    Resume,
    /// Panic with what this function makes of the arguments.
    Message(SymId, Vec<Held>, Pos),
    /// Panic because "`what` index (is `i`) should be `than` len (is `n`)".
    Index(Box<(&'static str, Held, &'static str, Held)>, Pos),
    /// A failed `assert_eq!`, or `assert_ne!` if the flag is not set.
    Unequal(Box<[(Shown, Tv); 2]>, bool, Pos),
    /// Make room for some more elements of a size in the vector or String that is
    /// there, then go on. The flag says that their number may be anything.
    Grow(Place, Held, bool, u64, Label),
}

struct Lower<'l, 'a, 's> {
    p: &'l mut Parser<'a>,
    c: &'l mut Checked,
    tt: &'l mut Types<'s>,
    sigs: &'s Sigs,
    /// A one-shot check does not need panic positions. A tracked library function forwards its caller.
    fixed_pos: Option<Pos>,
    /// Caller position for tracked `Clone::clone` calls (`c.clone()` and `#[derive(Clone)]`).
    clone_pos: Option<Pos>,
    /// Where each declaration is. For a reference, what it refers to; the length of a
    /// slice is in the local after its address.
    homes: &'l mut List<Place>,
    /// Shapes of tuples and the like, as far as they were needed.
    shapes: RefCell<Vec<(Tv, Rc<Shape>)>>,
    /// See `IrFn::mixes`.
    mixes: Cell<bool>,
    /// Where a result of several scalars goes.
    ret_to: Place,
    /// This is a `main` or test that returns a `Result` of this type: it stays in `ret_to`,
    /// and what is wrong is told at the end.
    outcome: Option<Tv>,
    /// The type that the function returns, as declared.
    returned: Tv,
    insts: List<Inst>,
    blocks: List<Block>,
    locals: Vec<Ty>,
    slots: Vec<Slot>,
    /// Per label: UNUSED, UNPLACED (something jumps to it), or its block.
    labels: List<u32>,
    dead: bool,
    /// `dead`, or `cleanup`: `emit` has more to do than to add an instruction.
    careful: bool,
    start: u32,
    /// Loops around the current block.
    depth: u32,
    block_depth: u32,
    loops: List<LoopTo>,
    /// Blocks to place at the end, and the `depth` they have.
    /// The last is where a panic there goes.
    rest: Vec<(Label, u32, Rest, Option<Label>)>,
    /// Where the code is that hands a panic on, after all that has to be freed.
    resume: Option<Label>,
    /// Where a panic goes after what is in `drops`: something is still to be freed that is not in there.
    beyond: Option<Label>,
    raw_access: bool,
    /// Does a panic free what is alive? The same for the whole function.
    cleanup: bool,
    /// Do the temporary values of the expression that is looked at go away at its end?
    top: bool,
    /// Is there anything to be done beside evaluating the next one: is it below such a one, or must some last for ever?
    odd: bool,
    cleaning: bool,
    /// What must be freed when the scope is left that it belongs to, oldest first.
    drops: Vec<Owned>,
    /// The values that go away in pieces, if there was one.
    cuts: Option<Box<Cuts>>,
    flags: flag::Flags,
    /// How the function must be lowered once more, see `Flags::how`.
    again: &'l mut flag::Apart,
    /// Where the innermost scope of temporary values begins in `drops`.
    floor: usize,
    /// Where the function returns after freeing something, and the local with the result.
    ret_label: Option<(Label, Option<Local>)>,
    /// The same for the end of the function, where that frees something differently than a `return`.
    end_label: Option<(Label, Option<Local>)>,
    /// What is evaluated now is returned before the end.
    early: bool,
    /// The type returned.
    ret: Ty,
    /// A reference is returned; with a length if the flag is set.
    ret_ref: Option<bool>,
    /// The function returns or keeps references.
    refs: bool,
    /// The temporary value of this node lasts as long as the variable that is being declared.
    lasting: u32,
    /// The value behind which something is borrowed without a `&` that is written, as before a method.
    borrowed: u32,
    /// Locals with the addresses in variables that may be made to refer to something else.
    vary: Vec<u32>,
    /// Slots that vectors and text in locals are copied to when a call needs their address.
    lent: Vec<(u32, Tv, Place)>,
    /// Texts that lowering has added to `strs`.
    texts: Vec<(&'static str, u32)>,
    /// The first of `strs` with each text, for so many of them, once there are many.
    firsts: (usize, std::collections::HashMap<String, u32>),
    /// The constants used so far that are not numbers or text.
    tables: Vec<(Tv, Holds, Arc<Table>)>,
    /// How many locals are parameters, in a function without text.
    params: u32,
    held: Vec<Shown>,
    /// Where to go if a `fmt` of the program says that it could not write something.
    fail: Option<Label>,
    /// More `flags` for each `Formatter` that is made.
    spec_flags: u64,
    spine: List<u32>,
    fn_line: u32,
    /// Characters before the item on its first line.
    col: u32,
    ascii: bool,
    /// Flags to assume of every node: the function has effects that the parser
    /// could not see.
    assume: u8,
    /// Something never runs, and what it calls need not be there.
    skipped: bool,
    /// A function that is called cannot be, which its declaration reports.
    too_many: bool,
}

/// Which parameters are passed by the address of a copy that then belongs to the function,
/// a bit for each. These are the ones with more than `BY_SCALARS` scalars, and others from
/// the largest on until the rest fits in 8 registers for F64 and 8 for everything else.
/// None if that is not enough.
pub fn by_address(tt: &Types, vars: &Vars, params: &[Tv], ret: Tv) -> Option<u8> {
    // A closure that keeps nothing may be called by its address, which needs a register too.
    let first = params.first().copied().unwrap_or(UNIT);
    let alone = tt.as_struct(first).is_some_and(|s| s.closure.is_some() && s.count == 0);
    // Nor is one with a `self` that is a reference, in the table of a `dyn`. If it cannot be there, `object` refuses that.
    let method = tt.get(first).is_some_and(|d| tt.is_ref(first) && !tt.is_unsized(vars.settle(d.elem)));
    let found = fits_in(tt, vars, params, ret, ROOM - (alone || method) as u64);
    if method && found.is_none() { fits_in(tt, vars, params, ret, ROOM) } else { found }
}
/// How many registers there are for parameters of each kind.
pub const ROOM: u64 = 8;
pub fn fits_in(tt: &Types, vars: &Vars, params: &[Tv], ret: Tv, room: u64) -> Option<u8> {
    if params.len() > 8 { return None }
    if (params.len() as u64) < room && params.iter().all(|&t| is_single(t)) { return Some(0) }
    let hidden = (tt.layout(vars, ret).scalars > 1) as u64;
    let (mut mask, mut list) = (0u8, vec![]);
    let mut needs = [[0u64; 2]; 8];
    for (i, &t) in params.iter().enumerate() {
        if is_single(t) {
            needs[i][is_float_ty(t) as usize] = (t != UNIT) as u64;
        } else if is_128_ty(t) {
            needs[i][0] = 2;
        } else if let Some(d) = tt.get(t) && tt.is_ref(t) {
            needs[i][0] = 1 + tt.is_unsized(vars.settle(d.elem)) as u64;
        } else if tt.layout(vars, t).scalars > BY_SCALARS {
            (needs[i][0], mask) = (1, mask | 1 << i);
        } else {
            list.clear();
            tt.scalars(vars, t, 0, &mut list);
            for s in &list { needs[i][s.0.is_float() as usize] += 1 }
        }
    }
    loop {
        let sum = |k: usize| needs.iter().map(|n| n[k]).sum::<u64>();
        if hidden + sum(0) <= room && sum(1) <= ROOM { return Some(mask) }
        let size = |i: usize| needs[i][0] + needs[i][1];
        let free = |&i: &usize| mask >> i & 1 == 0 && size(i) > 0 && !is_single(params[i]) && (!tt.is_ref(params[i]) || size(i) == 2 && tt.get(params[i]).is_some_and(|d| tt.kind(d.elem) == Some(Kind::Slice)));
        let largest = (0..params.len()).filter(free).max_by_key(|&i| (size(i), usize::MAX - i))?;
        needs[largest] = [1, 0];
        mask |= 1 << largest;
    }
}

/// With only scalar locals and operations, lowering introduces no calls,
/// dependencies or ABI checks beyond the function's own signature. Leave
/// everything else to the ordinary lowering path, including unresolved types.
pub fn scalar_body(p: &Parser, c: &Checked, params: &[Tv], ret: Tv) -> bool {
    if p.nodes.len() != c.tys.len() || params.len() > ROOM as usize || !is_single(ret) || !params.iter().copied().all(is_single)
        || c.vars.2.get() || !c.inner.is_empty() || !c.callees.all.is_empty() || !c.calls.is_empty() {
        return false;
    }
    // Inspect defaults without settling an unknown variable, which would
    // record an error even for a node that lowering never visits.
    let scalar = |t| {
        let t = c.vars.find(t);
        is_single(t) || t == NEVER || is_var(t) && matches!(c.vars.state(t), INT | FLOAT | ANY_NEVER)
    };
    c.decls.iter().all(|d| scalar(d.ty)) && p.nodes.iter().zip(c.tys.iter()).all(|(n, &t)| {
        match n.kind {
            K::Let => return true, // The declaration carries the type.
            K::Unit | K::Lit | K::Bool | K::Float | K::Char | K::Path | K::Neg | K::Not | K::Bin
            | K::And | K::Or | K::Assign | K::AssignOp | K::Cast | K::Block | K::If | K::While
            | K::Loop | K::Break | K::Continue | K::Return => {}
            K::Method if n.op < method::WRAPPING => {}
            _ => return false,
        }
        scalar(t)
    })
}

/// None if a function that is called cannot be, which its declaration reports. The code of the
/// closures in it goes into the table.
pub fn lower(p: &mut Parser, c: &mut Checked, tt: &mut Types, params: &[Tv], ret: Tv, body: u32, sym: SymId, at: (u32, u32)) -> Option<Lowered> {
    let mut ground = Ground { homes: List::filled(Place::Zero, c.decls.len()), ascii: p.lx.src.is_ascii() && !p.lx.src.contains(&b'\t'), apart: flag::Apart::default() };
    for k in 0..c.inner.len() { closure(p, c, tt, k, at, &mut ground)? }
    // That of a hidden type is known only now.
    let ret = c.vars.settle(ret);
    let whole = by_address(tt, &c.vars, params, ret)?;
    again(p, c, tt, &mut ground, |p, c, tt, ground| {
        let mut l = Lower::new(p, c, tt, at, ground);
        if ret >= STRUCT && l.sigs.starts(sym) { l.outcome = Some(ret) }
        let mut list = List::with_room(8);
        list.extend(params.iter().copied().zip(0..));
        let (count, promises, _) = l.enter(&list, ret, whole);
        if l.c.splits { l.collect_cuts(body); l.cut_apart() }
        for &(t, d) in list.iter() { l.settle_in(d, t, true) }
        l.expr(body, To::Return);
        l.end(Term::Unreachable);
        l.finished(sym, count, promises)
    })
}
/// End blocks where a panic goes elsewhere, and forget calls that never happen.
#[cold]
#[inline(never)]
fn split_up(low: &mut Lowered, sites: &[(u32, Label)], labels: &[u32], skipped: bool) {
    if !sites.is_empty() { unwind::split(&mut low.ir, sites, labels) }
    if !skipped { return }
    let mut called: Vec<SymId> = low.ir.insts.iter().filter_map(|i| match i { Inst::Call { callee, .. } | Inst::FnAddr(callee) => Some(*callee), _ => None }).collect();
    called.extend(low.ir.tables.iter().flat_map(|t| t.funcs.iter().map(|f| f.1)));
    low.callees.retain(|c| called.contains(c));
}
/// Lower a function, and again if parts of values that cannot say it themselves are moved away.
fn again<'a, 's>(p: &mut Parser<'a>, c: &mut Checked, tt: &mut Types<'s>, ground: &mut Ground, mut make: impl FnMut(&mut Parser<'a>, &mut Checked, &mut Types<'s>, &mut Ground) -> Option<Lowered>) -> Option<Lowered> {
    ground.apart = flag::Apart::default();
    let before = if tt.has_droppers() { Some(Before::of(p, c, ground)) } else { None };
    loop {
        let low = make(p, c, tt, ground);
        if !ground.apart.parts { return low }
        low?;
        let Some(before) = &before else { tt.sigs.lose("a type with a `Drop` was met too late".into()); return None };
        before.restore(p, c, ground);
    }
}
/// What lowering a function changes.
struct Before { strs: Vec<String>, callees: Vec<SymId>, homes: Vec<Place> }
impl Before {
    #[cold]
    #[inline(never)]
    fn of(p: &Parser, c: &Checked, ground: &Ground) -> Box<Before> { Box::new(Before { strs: p.strs.clone(), callees: c.callees.all.clone(), homes: ground.homes.to_vec() }) }
    #[cold]
    #[inline(never)]
    fn restore(&self, p: &mut Parser, c: &mut Checked, ground: &mut Ground) {
        (p.strs, c.callees) = (self.strs.clone(), Default::default());
        c.callees.add_all(&self.callees);
        ground.homes.copy_from_slice(&self.homes);
    }
}
/// What a function has in common with its closures. No two of them use the same variables of `homes`.
#[derive(Default)]
struct Ground { homes: List<Place>, ascii: bool, apart: flag::Apart }
/// One of the closures of a function.
fn closure(p: &mut Parser, c: &mut Checked, tt: &mut Types, k: usize, at: (u32, u32), ground: &mut Ground) -> Option<()> {
    let i = &mut c.inner[k];
    let (t, body, first, named, keeps) = (i.ty, i.body, i.decls.0, i.named, std::mem::take(&mut i.keeps));
    let (sym, l) = tt.as_struct(t).and_then(|s| Some((s.sym, &tt.closures[s.closure? as usize])))?;
    let ret = c.vars.settle(l.ret);
    let mut params: Vec<(Tv, u32)> = tt.parts(c.vars.settle(l.params), Kind::Tuple).iter().map(|t| c.vars.settle(*t)).zip(first..).collect();
    let (env, owned) = tt.handed(&c.vars, t);
    params.insert(0, (env, NONE));
    let types: Vec<Tv> = params.iter().map(|p| p.0).collect();
    let Some(whole) = by_address(tt, &c.vars, &types, ret) else {
        let n = p.nodes[i.node as usize];
        let m = "the closure, its parameters and result need more than 8 registers; group some parameters in a struct";
        p.diags.push(crate::diag("unsupported", n.start, n.end, m.into()));
        return None;
    };
    // Each function has texts of its own, and says itself what it calls.
    let (count_strs, callees) = (p.strs.len(), std::mem::take(&mut c.callees));
    let sigs = tt.sigs;
    let mut low = again(p, c, tt, ground, |p, c, tt, ground| {
        let mut l = Lower::new(p, c, tt, at, ground);
        l.fixed_pos = if l.sigs.check_only { Some(Pos::default()) } else if named { Some(Pos::CALLER) } else if l.tt.frame.std { Some(Pos::LIBRARY) } else { None };
        let (count, promises, from) = l.enter(&params, ret, whole);
        if l.c.splits { l.collect_cuts(body); l.cut_apart() }
        for (i, d) in keeps.iter().map(|k| k.decl).enumerate() {
            let (from, t) = l.field(from, t, i as u32);
            l.homes[d as usize] = match from {
                Place::Locals(at) if l.tt.is_ref(t) => Place::Ptr(Local(at), 0),
                // It may lead to something else at the next call, so it stays where it is. At offset 0 it would count as what
                // it leads to.
                Place::Ptr(at, off) if l.tt.is_ref(t) && l.c.decls[d as usize].mutable && l.tt.kind(env) == Some(Kind::RefMut) => {
                    l.c.decls[d as usize].mem = true;
                    if off > 0 { from } else {
                        let (a, by, to) = (l.emit(Inst::Get(at)), l.constant(Ty::Usize, 8), l.new_local(Ty::Usize));
                        let before = l.plain(BinOp::Sub, Ty::Usize, a, by);
                        l.store(Place::Locals(to.0), Ty::Usize, before);
                        Place::Ptr(to, 8)
                    }
                }
                // What it leads to is found once: the variable itself does not change for the next call.
                Place::Ptr(..) if l.tt.is_ref(t) => {
                    let Place::Locals(to) = l.new_locals(t) else { continue };
                    l.copy(from, Place::Locals(to), t);
                    Place::Ptr(Local(to), 0)
                }
                p => p,
            };
            l.settle_in(d, t, owned);
        }
        // Unlike variables, parts of a value go away in their order.
        l.drops.reverse();
        for &(t, d) in &params[1..] { l.settle_in(d, t, true) }
        l.whole(body, To::Return);
        l.end(Term::Unreachable);
        l.finished(sym, count, promises)
    })?;
    for i in &low.ir.insts { if let Inst::Call { callee, .. } | Inst::FnAddr(callee) = i && !low.callees.contains(callee) { low.callees.push(*callee) } }
    let mut strs = std::mem::take(&mut low.ir.strs);
    low.ir.strs = own_texts(&mut low.ir, &strs);
    strs.truncate(count_strs);
    (p.strs, c.callees, c.inner[k].keeps) = (strs, callees, keeps);
    if named && p.nodes[body as usize].kind == K::Call { c.inner[k].direct = passes_on(&low.ir) }
    // The item itself knows its places best.
    if !tt.from_text || !sigs.has_code(sym) { sigs.keep_code(sym, low) }
    Some(())
}

/// The function that the code of the name of a function calls first, if that is with just what it gets itself. What comes after it only
/// looks after values that are gone. As pointers to a function are compared, all of them should lead to one place.
fn passes_on(f: &IrFn) -> Option<SymId> {
    let mut copies: Vec<(SlotId, Local)> = vec![];
    let at = |v: Value| f.insts.get(v.0 as usize);
    for i in &f.insts {
        match i {
            Inst::Get(_) | Inst::SlotAddr(_) => {}
            Inst::Copy { to, from, .. } => match (at(*to)?, at(*from)?) { (Inst::SlotAddr(s), Inst::Get(l)) => copies.push((*s, *l)), _ => return None },
            Inst::Call { callee, args, ret, caller } => {
                let same = |i: usize, a: Value| match at(a) { Some(Inst::Get(l)) => l.0 as usize == i, Some(Inst::SlotAddr(s)) => copies.contains(&(*s, Local(i as u32))), _ => false };
                let fits = *ret == f.ret && *caller == Pos::default() && args.len() == f.param_count as usize && args.iter().enumerate().all(|(i, a)| same(i, *a));
                return fits.then_some(*callee);
            }
            _ => return None,
        }
    }
    None
}

/// The texts that a function uses out of `all`, which get new numbers in it.
fn own_texts(f: &mut IrFn, all: &[String]) -> Vec<String> {
    let mut used: Vec<u32> = vec![];
    let mut number = |n: &mut u32| *n = used.iter().position(|u| u == n).unwrap_or_else(|| { used.push(*n); used.len() - 1 }) as u32;
    for i in &mut f.insts { if let Inst::StrAddr(n) | Inst::PrintStr(n) = i { number(n) } }
    for b in &mut f.blocks { if let Term::Panic { msg, .. } = &mut b.term { number(msg) } }
    used.iter().map(|n| all[*n as usize].clone()).collect()
}

/// A function that a struct brings along: `drop(it)`, `clone(out, it)`, `eq(a, b)` or
/// `debug(out, it)`, or `shown(formatter, it)`, all of them addresses.
pub fn helper(sym: SymId, of: &Type, which: Helper, sigs: &Sigs) -> Option<Lowered> { as_needed(|| helper_once(sym, of, which, sigs)) }
fn helper_once(sym: SymId, of: &Type, which: Helper, sigs: &Sigs) -> Option<Lowered> {
    let mut tt = Types::new(sigs);
    tt.in_copy = true;
    let t = tt.known(of);
    if t == ERR { return None }
    tt.touch_parts(t);
    if let Helper::Call | Helper::CallOnce = which { return object::entry(sym, t, which == Helper::CallOnce, tt) }
    object::alone(&mut tt, |l| help(l, sym, t, which))
}
fn help(mut l: Lower, sym: SymId, t: Tv, which: Helper) -> Option<Lowered> {
    let a = Place::Ptr(l.new_local(Ty::Usize), 0);
    let b = if which == Helper::Drop { a } else { Place::Ptr(l.new_local(Ty::Usize), 0) };
    let (param_count, size) = (l.locals.len() as u32, l.layout(t).size as u32);
    let place = |param, unique| Promise { param, size, unique, out: which == Helper::Clone && unique };
    let promises = match which {
        Helper::Drop => vec![place(0, true)],
        Helper::Clone => vec![place(0, true), place(1, false)],
        Helper::Eq => vec![place(0, false), place(1, false)],
        Helper::Debug => vec![Promise { param: 0, size: 24, unique: true, out: false }, place(1, false)],
        Helper::Order | Helper::Total => vec![place(0, false), place(1, false)],
        Helper::Shown => vec![place(1, false)],
        Helper::Call | Helper::CallOnce => vec![],
    };
    match which {
        // One that is not declared here has no function of its own for this.
        Helper::Drop if l.tt.as_struct(t).is_none_or(|s| s.custom & Known::Drop.bit() != 0 && !s.marked()) => l.drop_value(a, t),
        Helper::Drop => {
            if l.tt.as_struct(t).is_some_and(|s| s.marked()) {
                let base = l.drops.len();
                if l.cleanup { l.own_what(What::Fields(a, t)) }
                l.ask_trait(Known::Drop, "drop", t, &[a], None);
                l.drops.truncate(base);
            }
            l.drop_fields(a, t)
        }
        Helper::Clone => {
            if let Some(s) = l.tt.as_struct(t) && !is_std(s.sym)
                && let Some(Sig::Struct(d)) = l.sigs.signature(s.sym) && d.clone_at.1 > 0 {
                l.clone_pos = Some(Pos { line: 0, col: d.clone_at.1 });
            }
            l.clone_fields(b, a, t);
        }
        Helper::Eq => {
            l.ret = Ty::Bool;
            let no = l.label();
            l.compare_fields(a, b, (t, t), no, false);
            let v = l.constant(Ty::Bool, 1);
            l.end(Term::Return(Some(v)));
            l.place_label(no);
            let v = l.constant(Ty::Bool, 0);
            l.end(Term::Return(Some(v)));
        }
        Helper::Debug => l.debug_fields(a, b, t, text::DEBUG),
        Helper::Shown => {
            l.ret = Ty::Bool;
            let failed = l.label();
            l.fail = Some(failed);
            l.debug_fields(Place::Zero, b, t, How::by(Local(0), true));
            let v = l.constant(Ty::Bool, 0);
            l.end(Term::Return(Some(v)));
            l.place_label(failed);
            let v = l.constant(Ty::Bool, 1);
            l.end(Term::Return(Some(v)));
        }
        Helper::Order | Helper::Total => {
            l.ret = Ty::I32;
            let v = l.ordered(|l, out, done| l.order_fields(a, b, t, which == Helper::Total, out, done));
            l.end(Term::Return(Some(v)));
        }
        Helper::Call | Helper::CallOnce => {}
    }
    if l.ret == Ty::Unit { l.end(Term::Return(None)) }
    let mut promises = if size > 0 { promises } else { vec![] };
    if l.tt.holds_cell(&l.c.vars, t) { promises.retain(|p| p.unique) }
    l.finished(sym, param_count, promises)
}

impl<'l, 'a, 's> Lower<'l, 'a, 's> {
    /// The parameters of the function, with their variables, and its result: how many locals they are,
    /// what is promised of them, and where the first one is.
    fn enter(&mut self, params: &[(Tv, u32)], ret: Tv, whole: u8) -> (u32, Vec<Promise>, Place) {
        self.returned = ret;
        let result = self.layout(ret);
        if self.outcome.is_none() {
            if result.scalars > 1 { self.ret_to = Place::Ptr(self.new_local(Ty::Usize), 0) }
            self.ret = if result.scalars == 1 { self.one_scalar(ret) } else { Ty::Unit };
        }
        if self.is_reference(ret) { (self.ret_ref, self.refs) = (Some(self.is_wide(ret)), true) }
        let (mut promises, mut first) = (vec![], Place::Zero);
        if let Place::Ptr(at, _) = self.ret_to { promises.push(Promise { param: at.0, size: result.size as u32, unique: true, out: true }) }
        for (i, &(t, d)) in params.iter().enumerate() {
            if let Some(d) = self.tt.get(t) && self.tt.is_ref(t) {
                // Two shared cells can be views of the same bytes, including
                // in the library routines that access them by integer address.
                if d.kind == Kind::Ref && self.tt.holds_cell(&self.c.vars, d.elem) {
                    self.raw_access = true;
                } else if !self.is_wide(t) && self.layout(d.elem).size > 0 {
                    promises.push(Promise { param: self.locals.len() as u32, size: self.layout(d.elem).size as u32, unique: d.kind == Kind::RefMut, out: false });
                }
            }
            let p = self.param(t, whole >> i & 1 != 0);
            if i == 0 { first = p }
            self.raw_access |= self.tt.as_struct(t).is_some_and(|s| matches!(s.role, Role::RawConst | Role::RawMut | Role::NonNull));
            if d != NONE { self.homes[d as usize] = p }
        }
        let count = self.locals.len() as u32;
        // A slice home is the first of two consecutive locals. Unpack indirect
        // parameters only after all the incoming registers have been assigned.
        if whole != 0 {
            for (i, &(t, d)) in params.iter().enumerate() {
                if whole >> i & 1 == 0 || !self.tt.is_ref(t) { continue }
                let from = if d == NONE { first } else { self.homes[d as usize] };
                let at = self.new_local(Ty::Usize);
                self.new_local(Ty::Usize);
                self.copy(from, Place::Locals(at.0), t);
                let p = Place::Ptr(at, 0);
                if d != NONE { self.homes[d as usize] = p }
                if i == 0 { first = p }
            }
        }
        if self.outcome.is_some() { self.ret_to = self.new_place(ret, false) }
        (count, promises, first)
    }
    /// A parameter, or what a closure keeps, becomes a variable, which has a value of type `t` already.
    fn settle_in(&mut self, d: u32, t: Tv, owned: bool) {
        let info = self.c.decls[d as usize];
        let home = self.homes[d as usize];
        // Move one that needs an address to where it has one.
        if (info.mem || t >= STRUCT && self.tt.holds_cell(&self.c.vars, t)) && let from @ Place::Locals(_) = self.own_place(home, t) {
            self.homes[d as usize] = self.new_slot(t);
            self.copy(from, self.homes[d as usize], t);
        }
        if t >= STRUCT && owned { self.own_decl(d, self.homes[d as usize], t) }
        // The promises are about what the parameter refers to at first.
        if info.mutable && t >= DEF && !self.tt.is_ref(t) { self.varying(self.homes[d as usize], t) }
        if info.mutable && self.tt.is_ref(t) && !info.mem {
            let Place::Ptr(from, _) = std::mem::replace(&mut self.homes[d as usize], Place::Zero) else { return };
            let Place::Ptr(to, _) = self.variable(d) else { return };
            self.copy(Place::Locals(from.0), Place::Locals(to.0), t);
        }
    }

    fn new(p: &'l mut Parser<'a>, c: &'l mut Checked, tt: &'l mut Types<'s>, (fn_line, col): (u32, u32), ground: &'l mut Ground) -> Self {
        let n = p.nodes.len();
        c.vars.2.set(false);
        let fixed_pos = if tt.sigs.check_only { Some(Pos::default()) } else {
            tt.frame.of.and_then(|s| {
                if tracks_sym(tt.sigs, s) { Some(Pos::CALLER) }
                else if is_std(s) { Some(Pos::LIBRARY) }
                else { None }
            })
        };
        let cleanup = pon_ir::cleanup();
        Lower {
            ascii: fixed_pos.is_none() && ground.ascii, assume: if c.passes_mut { ASG } else { 0 } | if c.vars.3.get() { CF } else { 0 },
            fixed_pos, clone_pos: None,
            homes: &mut ground.homes,
            insts: List::with_room(n + n / 4 + 4),
            blocks: List::with_room(n / 6 + 4),
            locals: Vec::with_capacity(8),
            labels: List::with_room(n / 6 + 4),
            slots: Vec::new(),
            dead: false, careful: cleanup, start: 0, depth: 0, block_depth: 0,
            loops: List::with_room(4), rest: Vec::new(), resume: None, beyond: None, raw_access: false, cleanup, cleaning: false, top: false, odd: !c.lasting.is_empty(), drops: Vec::new(), cuts: None, flags: flag::Flags::by(ground.apart), again: &mut ground.apart, floor: 0, held: Vec::new(), fail: None, spec_flags: 0, spine: List::with_room(8), lent: Vec::new(), texts: Vec::new(), firsts: Default::default(), tables: Vec::new(), params: 0,
            fn_line, col, ret_to: Place::Zero, outcome: None, returned: UNIT, shapes: RefCell::default(), mixes: Cell::new(false), ret_label: None, end_label: None, early: false, ret: Ty::Unit, too_many: false, skipped: false,
            ret_ref: None, refs: c.keeps, lasting: NONE, borrowed: NONE, vary: vec![],
            sigs: tt.sigs, p, c, tt,
        }
    }

    fn finished(mut self, sym: SymId, param_count: u32, promises: Vec<Promise>) -> Option<Lowered> {
        if let Some(t) = self.outcome { self.tell_outcome(t) }
        let mut i = 0;
        while i < self.rest.len() {
            let (label, depth, rest, pad) = std::mem::replace(&mut self.rest[i], (BlockId(0), 0, Rest::Panic(0, Pos::default()), None));
            if self.cleanup {
                self.drops.clear();
                self.cleaning = matches!(rest, Rest::Cleanup(..) | Rest::Resume);
                self.beyond = pad;
            }
            i += 1;
            self.depth = depth;
            self.place_label(label);
            self.remaining(rest);
        }
        self.depth = 0;
        *self.again = self.flags.found;
        self.no_tests();
        for (label, local) in [self.ret_label, self.end_label].into_iter().flatten() {
            self.place_label(label);
            let v = local.map(|l| self.emit(Inst::Get(l)));
            self.end(Term::Return(v));
        }
        for b in self.blocks.iter_mut() {
            match &mut b.term {
                Term::Jump(t) => t.0 = self.labels[t.0 as usize],
                Term::Branch { then, els, .. } => {
                    then.0 = self.labels[then.0 as usize];
                    els.0 = self.labels[els.0 as usize];
                }
                _ => {}
            }
        }
        if self.too_many { return None }
        if self.flags.too_long {
            let at = self.p.nodes.first().map_or((0, 0), |n| (n.start, n.end));
            self.p.diags.push(crate::diag("unsupported", at.0, at.1, "a part of a value that has a `Drop` is moved away here, and there is an array of more than 256 such values; put that array in a `Vec`".into()));
            return None;
        }
        if self.c.vars.2.get() || self.tt.is_over() { if !self.tt.is_over() { self.sigs.lose("a type in it is not known".into()) } return None }
        let callees = std::mem::take(&mut self.c.callees).all;
        let ir = IrFn {
            raw_access: self.raw_access,
            sym, locals: self.locals, param_count, ret: self.ret, insts: self.insts.exact(), blocks: self.blocks.exact(), slots: self.slots, promises, mixes: self.mixes.get(),
            strs: std::mem::take(&mut self.p.strs), tables: self.tables.into_iter().map(|t| t.2).collect(),
        };
        let mut low = Some(Lowered { ir, callees, uses: self.tt.all_uses() });
        // Where a type was not complete yet, a value may be missing: then all of this is done again.
        let again = self.tt.unmet && crate::types::was_missed();
        if !again && (self.skipped || !self.flags.sites.is_empty()) { split_up(low.as_mut()?, &self.flags.sites, &self.labels, self.skipped) }
        low
    }
    /// Report the outcome of a main function or test after dropping its locals.
    fn tell_outcome(&mut self, t: Tv) {
        let Some((label, _)) = self.ret_label.take() else { return };
        self.place_label(label);
        self.report_outcome(self.ret_to, t);
    }
    fn report_outcome(&mut self, at: Place, t: Tv) {
        if t == UNIT { return self.end(Term::Return(None)) }
        let Some(&error) = self.tt.parts(t, Kind::Result).get(1) else {
            // ExitCode carries one byte. This block runs after local drops.
            let byte = self.load(at, Ty::U8);
            let code = self.emit(Inst::Cast { from: Ty::U8, to: Ty::I32, a: byte });
            self.emit(Inst::CallC { f: CFn::Exit, args: vec![code] });
            self.end(Term::Unreachable);
            return;
        };
        let (fine, wrong) = (self.label(), self.label());
        let cond = self.second(at, t);
        self.end(Term::Branch { cond, then: wrong, els: fine });
        self.place_label(wrong);
        let out = self.new_text();
        self.say_text(out, "Error: ");
        let p = self.field(at, t, 1).0;
        self.show_at(out, p, self.c.vars.settle(error), text::DEBUG);
        self.say_text(out, "\n");
        let (addr, len) = (self.word(out, 0), self.word(out, 2));
        let two = self.constant(Ty::I32, 2);
        self.emit(Inst::CallC { f: CFn::Write, args: vec![two, addr, len] });
        self.drop_value(p, error);
        let code = self.constant(Ty::I32, 1);
        self.emit(Inst::CallC { f: CFn::Exit, args: vec![code] });
        self.end(Term::Unreachable);
        self.place_label(fine);
        let (value, ok) = self.field(at, t, 0);
        self.report_outcome(value, ok);
    }
    /// End here with the text `strs[msg]`.
    fn panic(&mut self, msg: u32, pos: Pos) {
        let text = &self.p.strs[msg as usize];
        if !text.contains('\0') { return self.end(Term::Panic { msg, pos }) }
        let len = text.len() as u64;
        let (addr, len) = (self.emit(Inst::StrAddr(msg)), self.constant(Ty::Usize, len));
        self.emit(Inst::PanicBytes { addr, len, pos });
        self.end(Term::Unreachable)
    }
    /// The code of a block that was put off.
    fn remaining(&mut self, rest: Rest) {
        match rest {
            Rest::Panic(msg, pos) => self.panic(msg, pos),
            Rest::Resume => {
                self.emit(Inst::CallC { f: CFn::Resume, args: vec![] });
                self.end(Term::Unreachable);
            }
            Rest::Cleanup(what, next) | Rest::Free(what, next) => { self.free(what); self.forget_cuts(); self.jump(next) }
            Rest::Message(f, args, pos) => {
                let out = self.new_slot(STRING);
                let mut list = vec![self.address(out)];
                for a in args { let v = self.take(a); list.push(v) }
                self.run(f, list, Ty::Unit);
                self.panic_with(out, pos);
            }
            Rest::Index(why, pos) => {
                let (what, i, than, len) = *why;
                let out = self.new_slot(STRING);
                let i = self.take(i);
                let mut args = vec![self.address(out)];
                args.extend(self.literal(what));
                args.push(i);
                args.extend(self.literal(than));
                args.push(self.take(len));
                self.run(f::index_message, args, Ty::Unit);
                self.panic_with(out, pos);
            }
            Rest::Unequal(sides, equal, pos) => self.unequal(*sides, equal, NONE, pos),
            Rest::Grow(p, more, any, size, back) => {
                let (bytes, large) = (size == 1, size > 1024);
                let (at, cap, size) = (self.word(p, 0), self.word(p, 1), self.constant(Ty::Usize, size));
                let (new, at) = if let (Held::Num(1), false) = (&more, large) {
                    let new = if bytes { self.run(f::grown_bytes, vec![cap, size], Ty::Usize) } else { self.run(f::doubled, vec![cap], Ty::Usize) };
                    let bytes = self.plain(BinOp::Mul, Ty::Usize, new, size);
                    (new, self.run(f::lengthen, vec![at, bytes], Ty::Usize))
                } else {
                    let (len, more) = (self.word(p, 2), self.take(more));
                    let need = self.plain(BinOp::Add, Ty::Usize, len, more);
                    let new = self.run(if bytes { f::grown_bytes } else if large { f::grown_large } else { f::grown }, vec![cap, need], Ty::Usize);
                    // What is in memory already, once or twice, cannot be too much to count.
                    if any { (new, self.run(f::resize, vec![at, new, size], Ty::Usize)) } else {
                        let bytes = self.plain(BinOp::Mul, Ty::Usize, new, size);
                        (new, self.run(f::lengthen, vec![at, bytes], Ty::Usize))
                    }
                };
                self.set_word(p, 0, at);
                self.set_word(p, 1, new);
                self.jump(back);
            }
        }
    }
    fn later(&mut self, label: Label, rest: Rest) { self.delay(label, rest, self.drops.len()) }

    // -------------------------------------------- Emitting

    #[inline(always)]
    fn emit(&mut self, i: Inst) -> Value {
        if self.careful { return self.emit_carefully(i) }
        self.insts.push(i);
        Value(self.insts.len() as u32 - 1)
    }
    #[inline(never)]
    fn emit_carefully(&mut self, i: Inst) -> Value {
        if self.dead { return NO_VALUE }
        self.insts.push(i);
        let v = Value(self.insts.len() as u32 - 1);
        if self.cleanup { self.may_land(v) }
        v
    }
    /// Remember where a panic of this instruction, which is the last one, goes.
    fn may_land(&mut self, v: Value) {
        if !self.cleaning && (self.beyond.is_some() || !self.drops.is_empty()) && self.insts[v.0 as usize].can_panic() && let Some(pad) = self.pad() {
            self.flags.sites.push((v.0, pad));
        }
    }

    fn new_local(&mut self, ty: Ty) -> Local {
        self.locals.push(ty);
        Local(self.locals.len() as u32 - 1)
    }

    fn label(&mut self) -> Label {
        self.labels.push(UNUSED);
        BlockId(self.labels.len() as u32 - 1)
    }

    fn expect(&mut self, label: Label) {
        let l = &mut self.labels[label.0 as usize];
        if *l == UNUSED { *l = UNPLACED }
    }

    /// Panic with a text of the program where rustc makes a `String` of it.
    fn panic_with_text(&mut self, msg: u32, pos: Pos) {
        let addr = self.emit(Inst::StrAddr(msg));
        let len = self.constant(Ty::Usize, self.p.strs[msg as usize].len() as u64);
        self.emit(Inst::PanicBytes { addr, len, pos });
        self.end(Term::Unreachable);
    }

    /// End the current block.
    fn end(&mut self, term: Term) {
        if self.dead { return }
        match &term {
            Term::Jump(t) => self.expect(*t),
            Term::Branch { then, els, .. } => { self.expect(*then); self.expect(*els) }
            Term::Panic { msg, pos } if self.cleanup && self.lands(*msg, *pos) => return,
            _ => {}
        }
        if self.cuts.is_some() {
            match term {
                Term::Jump(t) => self.carry(t),
                Term::Branch { then, els, .. } => { self.carry(then); self.carry(els) }
                _ => {}
            }
        }
        self.blocks.push(Block { start: self.start, end: self.insts.len() as u32, term, loop_depth: self.block_depth });
        (self.dead, self.careful) = (true, true);
    }

    /// End the block with a panic that frees something first, or whose text whoever catches it gets in another way.
    #[inline(never)]
    fn lands(&mut self, msg: u32, pos: Pos) -> bool {
        // Rust's library makes these with what it knows of the error, or with a text that it is given.
        let text = &*self.p.strs[msg as usize];
        if pon_ir::cleanup() && (self.tt.frame.std && ["RefCell already", "a Display implementation", "out of bounds access", "window size"].iter().any(|t| text.starts_with(t)) || pos == Pos::LIBRARY && text.starts_with("a formatting trait") && text.ends_with(": Error")) {
            self.panic_with_text(msg, pos);
            return true;
        }
        if self.cleaning || self.beyond.is_none() && self.drops.is_empty() { return false }
        let addr = self.emit(Inst::StrAddr(msg));
        let len = self.constant(Ty::Usize, self.p.strs[msg as usize].len() as u64 | if pon_ir::cleanup() { pon_ir::LASTS } else { 0 });
        self.emit(Inst::PanicBytes { addr, len, pos });
        self.end(Term::Unreachable);
        true
    }

    fn jump(&mut self, to: Label) { self.end(Term::Jump(to)) }

    /// Begin the block of a label. The previous block has ended. If nothing
    /// jumps to the label, the code that follows is dead too.
    fn place_label(&mut self, label: Label) {
        debug_assert!(self.dead);
        if self.labels[label.0 as usize] == UNUSED { return }
        self.labels[label.0 as usize] = self.blocks.len() as u32;
        self.start = self.insts.len() as u32;
        self.block_depth = self.depth;
        (self.dead, self.careful) = (false, self.cleanup);
        if self.cuts.is_some() { self.arrive(label) }
    }

    fn pos_of(&self, n: Node) -> Pos { self.pos(self.p.place(n.start, n.end)) }
    /// The place of a method: from its name on.
    fn name_site(&self, n: Node) -> u32 { self.p.name_place(self.p.extra[n.b as usize - NAME + 2], n.end) }
    fn pos(&self, at: u32) -> Pos {
        if let Some(pos) = self.fixed_pos { return pos }
        let lines = &self.p.lx.lines;
        let i = lines.partition_point(|&l| l <= at);
        let start = if i == 0 { 0 } else { lines[i - 1] };
        let col = if self.ascii {
            at - start
        } else {
            let before = self.p.raw(start, at);
            // Of what macros made, `Map::positions` counts the characters.
            if self.p.lx.marked { before.iter().filter(|&&c| c & 0xC0 != 0x80).count() as u32 } else { crate::columns::count(before) }
        };
        // The first line is the only one that starts outside the item.
        let before = if i == 0 { self.col } else { 0 };
        // Less than 0 if the text of a constant begins in a later line than the item.
        Pos { line: (i as i32).wrapping_sub(self.fn_line as i32).max(0) as u32, col: before + col + 1 }
    }

    fn constant(&mut self, ty: Ty, v: u64) -> Value {
        let bits = match ty.bits() { 64 => v, n => v & ((1 << n) - 1) };
        self.emit(Inst::Const { ty, bits })
    }

    /// Deliver a value that has been computed. `v` is NO_VALUE for `()`.
    #[inline]
    fn finish(&mut self, v: Value, to: To) -> Value {
        match to {
            To::Value | To::Nowhere => {}
            To::Local(l) => { self.emit(Inst::Set(l, v)); }
            // Only structs and arrays go to places, and they deliver themselves.
            To::Place(_) | To::Ref(..) => debug_assert!(self.dead || v == NO_VALUE),
            To::Return => self.ret(v),
        }
        v
    }
    /// Return a scalar, or NO_VALUE if there is none.
    fn ret(&mut self, v: Value) {
        if self.drops.is_empty() && self.outcome.is_none() || self.dead { return self.end(Term::Return((v != NO_VALUE).then_some(v))) }
        let end = self.c.splits && !self.early && self.outcome.is_none();
        let (label, local) = match if end { self.end_label } else { self.ret_label } {
            Some(r) => r,
            None => {
                let local = if self.ret == Ty::Unit { None } else { Some(self.new_local(self.ret)) };
                let label = self.label();
                *if end { &mut self.end_label } else { &mut self.ret_label }.insert((label, local))
            }
        };
        if let Some(l) = local { self.emit(Inst::Set(l, v)); }
        self.leave(0, label);
    }

    /// For an expression that ends in several places: where each of them puts
    /// the value, given where the whole should. `To::Value` needs a local.
    fn spread(&mut self, id: u32, to: To) -> To {
        if !matches!(to, To::Value) { return to }
        match self.scalar(id) { Ty::Unit => To::Nowhere, ty => To::Local(self.new_local(ty)) }
    }
    /// The other half of `spread`, once the places have joined again.
    fn gather(&mut self, asked: To, used: To) -> Value {
        match (asked, used) { (To::Value, To::Local(l)) => self.emit(Inst::Get(l)), _ => NO_VALUE }
    }

    // -------------------------------------------- Operands

    fn flags(&self, id: u32) -> u8 { self.p.nodes[id as usize].flags | self.assume }

    /// Evaluate an operand before others whose combined flags are `later`.
    #[inline(always)]
    fn hold(&mut self, id: u32, later: u8) -> Held {
        let n = self.p.nodes[id as usize];
        if later & CF != 0 {
            match n.kind {
                K::Lit | K::Bool | K::Char | K::Float | K::Const | K::Number => return Held::Later(id),
                K::Path if later & ASG == 0 => return Held::Later(id),
                _ => {}
            }
        }
        let v = self.expr(id, To::Value);
        self.keep(v, id, later)
    }

    /// Keep a value of `id`'s type while the rest is evaluated.
    #[inline(always)]
    fn keep(&mut self, v: Value, id: u32, later: u8) -> Held { if later & CF == 0 { Held::Now(v) } else { self.keep_in(v, id) } }
    fn keep_in(&mut self, v: Value, id: u32) -> Held {
        let ty = self.scalar(id);
        if ty == Ty::Unit { return Held::Now(NO_VALUE) }
        self.keep_as(v, ty)
    }
    fn keep_as(&mut self, v: Value, ty: Ty) -> Held {
        let l = self.new_local(ty);
        self.emit(Inst::Set(l, v));
        Held::Local(l)
    }

    #[inline(always)]
    fn take(&mut self, h: Held) -> Value { if let Held::Now(v) = h { v } else { self.take_in(h) } }
    fn take_in(&mut self, h: Held) -> Value {
        match h {
            Held::Now(v) => v,
            Held::Local(l) => self.emit(Inst::Get(l)),
            Held::Later(id) => self.expr(id, To::Value),
            Held::Num(n) => self.constant(Ty::Usize, n),
        }
    }

    // -------------------------------------------- Expressions

    /// Evaluate an expression at whose end its temporary values go away.
    #[inline(always)]
    fn whole(&mut self, id: u32, to: To) -> Value {
        // These have no temporary values of their own.
        if matches!(self.p.nodes[id as usize].kind, K::Bin | K::Path | K::Lit | K::Bool) { self.expr(id, to) } else { self.whole_in(id, to) }
    }
    #[inline(never)]
    fn whole_in(&mut self, id: u32, to: To) -> Value {
        if self.odd && self.must_last(id) { self.not_kept(id) }
        let outer = (self.top, self.odd);
        (self.top, self.odd) = (true, true);
        let v = self.expr_in(id, to);
        (self.top, self.odd) = outer;
        v
    }
    #[inline(always)]
    fn expr(&mut self, id: u32, to: To) -> Value { if self.odd { self.odd_expr(id, to) } else { self.expr_in(id, to) } }
    #[inline(never)]
    fn odd_expr(&mut self, id: u32, to: To) -> Value {
        if self.must_last(id) { self.not_kept(id) }
        let outer = (self.top, self.odd);
        (self.top, self.odd) = (false, !self.c.lasting.is_empty());
        let v = self.expr_in(id, to);
        (self.top, self.odd) = outer;
        v
    }
    /// A call that does not come back.
    #[cold]
    #[inline(never)]
    fn last_call(&mut self, id: u32, n: Node) -> Value {
        match n.kind {
            K::Method => self.method(id, n, To::Nowhere),
            K::Invoke => self.invoke(n, To::Nowhere),
            _ => self.call(SymId(n.a), None, n, To::Nowhere),
        };
        self.end(Term::Unreachable);
        NO_VALUE
    }
    fn expr_in(&mut self, id: u32, to: To) -> Value {
        let n = self.p.nodes[id as usize];
        if (self.refs || matches!(to, To::Ref(..))) && self.is_reference(self.c.ty(id)) && let Some(v) = self.reference(id, n, to) { return v }
        // A value that nobody wants goes away after all that is in the block.
        if matches!(to, To::Nowhere) && matches!(n.kind, K::Block | K::If | K::Loop | K::Match) && self.tt.owns(&self.c.vars, self.c.ty(id)) { self.place(id, false); return NO_VALUE }
        let v = match n.kind {
            K::Call | K::Method | K::Invoke if self.c.never(id, &n) => return self.last_call(id, n),
            K::Lit => {
                if matches!(to, To::Nowhere) { return NO_VALUE }
                if is_128_ty(self.ty(id)) { return self.lit128(id, n, to) }
                let ty = self.scalar(id);
                self.constant(ty, n.a as u64 | (n.b as u64) << 32)
            }
            K::Bool if n.op != 0 => self.emit(Inst::Checked),
            K::Bool => self.constant(Ty::Bool, n.a as u64),
            K::Char => self.constant(Ty::U32, n.a as u64),
            K::Float | K::Const | K::Number => {
                if is_128_ty(self.ty(id)) { return self.lit128(id, n, to) }
                let ty = self.scalar(id);
                self.emit(Inst::Const { ty, bits: n.a as u64 | (n.b as u64) << 32 })
            }
            K::Deref if matches!(to, To::Nowhere) => { self.discarded_deref(id, n); NO_VALUE }
            K::Path | K::Field | K::Index | K::Deref => {
                let from = self.place(id, false);
                let t = self.ty(id);
                if matches!(to, To::Nowhere) { return NO_VALUE }
                if !is_single(t) {
                    if self.cuts.is_some() { self.cut_moved(id) }
                    return self.deliver(from, t, to, true);
                }
                self.load(from, machine(t))
            }
            K::Unit | K::Err | K::Done | K::Let | K::Long | K::Range => NO_VALUE,
            K::Ref if matches!(to, To::Nowhere) && n.op & LASTS != 0 => { self.discarded_ref(id, n); NO_VALUE }
            // Where a value is wanted, what it refers to is copied, as for `&n` in arithmetic.
            K::Ref if self.c.ty(id) != REF_STR && !self.is_list(n.a) => return self.expr(n.a, to),
            // Only a statement, since `reference` has seen to all others.
            K::Str | K::Ref | K::Part => { self.view(id); NO_VALUE }
            K::Table => { let (t, from) = (self.c.ty(id), self.table(id)); return self.hand(from, t, to, false) }
            K::Make => return self.make(id, n, to),
            K::Concat => return self.concat(id, to),
            K::Exit => return self.exit_expr(n),
            K::Raw => return self.raw(id, n, to),
            K::Invoke => return self.invoke(n, to),
            K::Object if self.is_reference(self.c.ty(id)) => { self.view(id); NO_VALUE }
            K::Closure | K::Point | K::Object | K::Struct | K::Array | K::Repeat | K::Tuple | K::Variant | K::Nothing => { self.build(id, n, to); return NO_VALUE }
            K::Match => return self.match_expr(id, n, to),
            K::Try => return self.attempt(n, to),
            // Only in conditions, and as a statement.
            K::Is | K::Bind => NO_VALUE,
            K::Bin if is_128_ty(self.ty(n.a)) => return self.binary128(id, to),
            K::Bin => self.binary(id),
            K::Not if is_128_ty(self.ty(id)) => return self.not128(id, n, to),
            K::Not => {
                let a = self.expr(n.a, To::Value);
                let ty = self.scalar(id);
                self.emit(Inst::Not { ty, a })
            }
            K::Same => self.same(n),
            K::Neg if is_128_ty(self.ty(id)) => return self.neg128(n, to),
            K::Neg => self.neg_expr(id, n),
            K::And | K::Or => return self.logic(id, n, to),
            K::Cast if is_128_ty(self.ty(n.a)) || is_128_ty(n.op as Tv) => return self.cast128(n, n.op as Tv, to),
            K::Cast if self.ty(n.a) >= STRUCT => self.number_of_variant(n),
            K::Cast => {
                let a = self.expr(n.a, To::Value);
                let (from, ty) = (self.scalar(n.a), machine(n.op as Tv));
                if from == ty { a } else { self.emit(Inst::Cast { from, to: ty, a }) }
            }
            K::Method => return self.method(id, n, to),
            K::Call if let Some(v) = self.write_at_once(id, n, to) => return v,
            K::Call => return self.call(SymId(n.a), None, n, to),
            K::Assign => { self.assign(n); NO_VALUE }
            K::AssignOp if is_128_ty(self.ty(n.a)) => { self.assign_op128(n); NO_VALUE }
            K::AssignOp => { self.assign_op(n); NO_VALUE }
            K::Block => return self.block(n, to),
            K::If => return self.if_expr(id, to),
            K::While => { self.while_loop(n); NO_VALUE }
            K::For => { self.for_loop(n); NO_VALUE }
            K::Loop => return self.loop_expr(id, n, to),
            K::Break => return self.break_expr(n),
            K::Continue => {
                if let Some(l) = self.loops.iter().rev().nth(n.b as usize) {
                    let (base, next) = (l.base, l.next);
                    self.leave(base, next);
                }
                return NO_VALUE;
            }
            K::Return => {
                let early = std::mem::replace(&mut self.early, true);
                if n.a != NONE { self.expr(n.a, To::Return); } else { self.ret(NO_VALUE) }
                self.early = early;
                return NO_VALUE;
            }
            K::Print => return self.print(id, n, to),
            K::Assert => { self.assert_expr(n); NO_VALUE }
            K::AssertCmp => { self.assert_cmp(id, n); NO_VALUE }
            K::Panic => {
                let pos = self.pos_of(n);
                self.panic(n.c, pos);
                return NO_VALUE;
            }
        };
        self.finish(v, to)
    }

    #[inline(never)]
    fn exit_expr(&mut self, n: Node) -> Value {
        if n.a == NONE {
            self.emit(Inst::CallC { f: CFn::Abort, args: vec![] });
        } else {
            let a = self.expr(n.a, To::Value);
            self.emit(Inst::CallC { f: CFn::Exit, args: vec![a] });
        }
        self.end(Term::Unreachable);
        NO_VALUE
    }
    #[inline(never)]
    fn neg_expr(&mut self, id: u32, n: Node) -> Value {
        let ty = self.scalar(id);
        let a = self.p.nodes[n.a as usize];
        let bits = a.a as u64 | (a.b as u64) << 32;
        match a.kind {
            K::Lit => self.constant(ty, bits.wrapping_neg()),
            K::Float => self.constant(ty, bits ^ 1 << (ty.bits() - 1)),
            _ => {
                let a = self.expr(n.a, To::Value);
                let trap = !ty.is_float();
                let pos = if trap { self.neg_pos(n) } else { Pos::default() };
                self.emit(Inst::Neg { ty, a, trap, pos })
            }
        }
    }
    /// Where a negation panics: behind a reference that is a function of Rust's library.
    fn neg_pos(&self, n: Node) -> Pos { if self.tt.is_ref(self.c.ty(n.a)) { Pos::LIBRARY } else { self.pos_of(n) } }
    #[inline(never)]
    fn assign_op(&mut self, n: Node) {
        if self.ty(n.a) == STRING {
            let place = self.place(n.a, false);
            let place = self.stable(place, CF | self.flags(n.b));
            self.append_expr(place, n.b);
            return;
        }
        let (place, b) = if n.c != 0 {
            // A trait assignment in the template evaluates its receiver first.
            let p = self.place(n.a, false);
            (self.stable(p, self.flags(n.b)), Held::Now(self.right(n.op, n.b)))
        } else {
            let b = self.right(n.op, n.b);
            let ty = if n.op == 8 || n.op == 9 { Ty::U64 } else { self.scalar(n.a) };
            let b = if self.flags(n.a) & CF != 0 { self.keep_as(b, ty) } else { Held::Now(b) };
            (self.place(n.a, false), b)
        };
        let ty = self.scalar(n.a);
        let a = self.load(place, ty);
        let b = self.take(b);
        let v = self.arith(n.op, n.a, a, b, self.p.place(n.start, n.end));
        self.store(place, ty, v);
    }
    #[inline(never)]
    fn break_expr(&mut self, n: Node) -> Value {
        let Some(l) = self.loops.iter().rev().nth(n.b as usize) else { return NO_VALUE };
        let (exit, to, base) = (l.exit, l.to, l.base);
        if n.a != NONE { self.expr(n.a, to); } else { self.finish(NO_VALUE, unit(to)); }
        self.leave(base, exit);
        NO_VALUE
    }
    #[inline(never)]
    fn assert_expr(&mut self, n: Node) {
        let (ok, bad) = (self.label(), self.label());
        let (base, floor) = self.scope();
        self.condition(n.a, ok, bad, base);
        if n.b == NONE { let pos = self.pos_of(n); self.later(bad, Rest::Panic(n.c, pos)) } else {
            self.place_label(bad);
            self.expr(n.b, To::Nowhere);
            // What the message made is not there if the assertion holds.
            self.drops.truncate(base);
        }
        self.floor = floor;
        self.place_label(ok);
    }

    // -------------------------------------------- References

    fn is_reference(&self, t: Tv) -> bool { t == REF_STR || self.tt.is_ref(t) }
    /// Does a reference of this type have a length?
    fn is_wide(&self, t: Tv) -> bool { t == REF_STR || self.tt.get(t).is_some_and(|d| self.tt.is_unsized(self.c.vars.settle(d.elem))) }
    /// Does this call write its result where it should go, whatever it is?
    fn delivers(&self, n: Node) -> bool {
        matches!(n.kind, K::Call | K::Invoke | K::Try | K::Raw) || n.kind == K::Method && (n.op >= method::BY_VALUE || matches!(n.op, method::REMOVE | method::SWAP_REMOVE | method::IS_SOME..))
    }
    /// An expression whose type is that of a reference. None if `expr` knows what to do.
    fn reference(&mut self, id: u32, n: Node, to: To) -> Option<Value> {
        if matches!(n.kind, K::Block | K::If | K::Loop | K::Match) && !matches!(to, To::Value | To::Local(_)) { return None }
        let wide = match to {
            To::Ref(_, wide) => wide,
            To::Return => self.ret_ref?,
            // The number that it leads to is wanted.
            To::Value | To::Local(_) if self.is_place(id) || n.kind == K::Ref => return None,
            To::Value | To::Local(_) => {
                let p = self.place(id, true);
                let v = self.load(p, self.scalar(id));
                return Some(self.finish(v, to));
            }
            _ => return None,
        };
        // The callee may give a `&String` where a `&str` is wanted.
        if self.delivers(n) && self.is_wide(self.c.ty(id)) == wide { return None }
        self.keep_borrowed(n);
        let words = if let To::Ref(p, _) = to { p } else { self.ret_to };
        if wide {
            let v = self.view(id);
            let [at, len] = self.both(v);
            self.set_word(words, 0, at);
            self.set_word(words, 1, len);
            if matches!(to, To::Return) { self.ret(NO_VALUE) }
        } else {
            let p = self.lent(id, true);
            let at = self.address(p);
            if matches!(to, To::Return) { self.ret(at) } else { self.set_word(words, 0, at) }
        }
        Some(NO_VALUE)
    }

    /// A call of a value.
    #[inline(never)]
    fn invoke(&mut self, n: Node, to: To) -> Value {
        let of = match self.tt.get(self.ty(n.a)) { Some(d) if self.tt.is_ref(self.ty(n.a)) => self.c.vars.settle(d.elem), _ => self.ty(n.a) };
        // A `Box` of something that is called once goes along whole.
        let whole = self.tt.boxed(of);
        let Some((sym, i)) = self.tt.as_struct(whole.unwrap_or(of)).and_then(|s| Some((s.sym, s.closure? as usize))) else { return NO_VALUE };
        let (l, mut types) = (&self.tt.closures[i], [UNIT; 8]);
        let ret = if self.c.vars.find(l.ret) == NEVER { NEVER } else { self.c.vars.settle(l.ret) };
        for (t, p) in types[1..].iter_mut().zip(self.tt.parts(self.c.vars.settle(l.params), Kind::Tuple)) { *t = self.c.vars.settle(*p) }
        let (env, owned) = if whole.is_some() { (of, true) } else { self.tt.handed(&self.c.vars, of) };
        types[0] = env;
        // Of a pointer, the address is what is handed, and a `dyn` has a table.
        let callee = (whole.is_none() && !self.tt.is_pointer(of) && !self.tt.is_object(of)).then_some(sym);
        if let Some(sym) = callee { self.c.callees.add(sym); }
        self.call_with(callee, (types, ret, u8::MAX), Some((n.a, owned)), n, to)
    }

    #[cold]
    #[inline(never)]
    fn discarded_deref(&mut self, id: u32, n: Node) {
        self.keep_borrowed(n);
        self.place(id, false);
    }
    #[cold]
    #[inline(never)]
    fn discarded_ref(&mut self, id: u32, n: Node) {
        self.keep_borrowed(n);
        if self.is_wide(self.c.ty(id)) { self.view(id); } else { self.place(id, false); }
    }
    #[cold]
    #[inline(never)]
    fn wild_let(&mut self, n: Node, temps: usize) {
        if n.b != NONE {
            let t = self.c.vars.settle(self.c.ty(n.b));
            // In `let _ = &f();` what `f` gives stays until the end of the block.
            if n.flags & HELD != 0 && t >= STRUCT && !self.tt.owns(&self.c.vars, t) {
                let p = self.new_place(t, false);
                self.expr_into(n.b, p, t);
            } else { self.expr(n.b, To::Nowhere); }
        }
        self.unwind(temps);
        if n.flags & SEMI == 0 {
            for o in &mut self.drops[temps..] { o.lasts = false }
        }
    }
    /// If this is a `&` whose temporary value lasts as long as a variable, say so.
    fn keep_borrowed(&mut self, mut n: Node) {
        while n.kind == K::Deref { n = self.p.nodes[n.a as usize] }
        if n.kind != K::Ref || n.op & LASTS == 0 { return }
        let mut of = n.a;
        while let K::Field | K::Index | K::Part | K::Deref | K::Ref = self.p.nodes[of as usize].kind {
            let node = self.p.nodes[of as usize];
            of = if node.kind == K::Deref && node.op == LENT { node.b } else { node.a };
        }
        self.lasting = of;
    }
    /// The place of a variable as that of its own value, not of what it refers to.
    fn own_place(&self, home: Place, t: Tv) -> Place { match home { Place::Ptr(l, 0) if self.tt.is_ref(t) => Place::Locals(l.0), p => p } }
    /// What the value of type `t` at `p` leads to, or the place itself if it is no reference.
    fn led(&mut self, p: Place, t: Tv) -> Place {
        if !self.tt.is_ref(t) { return p }
        if let Place::Locals(l) = p { Place::Ptr(Local(l), 0) } else { Place::Val(self.load(p, Ty::Usize), 0) }
    }
    /// Deliver the value of type `t` at `from`, whatever it is. `moved`: it is no longer there.
    fn hand(&mut self, from: Place, t: Tv, to: To, moved: bool) -> Value {
        let t = self.c.vars.settle(t);
        if is_single(t) { let v = self.load(from, machine(t)); return self.finish(v, if t == UNIT { unit(to) } else { to }) }
        if !self.is_reference(t) { return self.deliver(from, t, to, moved) }
        let words = match to {
            To::Ref(p, wide) => Some((p, wide)),
            To::Return => self.ret_ref.map(|wide| (self.ret_to, wide)),
            To::Nowhere => return NO_VALUE,
            _ => None,
        };
        let inner = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
        let Some((words, wide)) = words else {
            // The number that it leads to is wanted.
            let p = self.led(from, t);
            let v = if is_single(inner) { self.load(p, machine(inner)) } else { NO_VALUE };
            return self.finish(v, to);
        };
        if wide {
            let v = if self.is_wide(t) { self.words_at(from) } else { let p = self.led(from, t); self.view_at(p, inner) };
            let [at, len] = self.both(v);
            self.set_word(words, 0, at);
            self.set_word(words, 1, len);
            if matches!(to, To::Return) { self.ret(NO_VALUE) }
        } else {
            let at = self.word(from, 0);
            if matches!(to, To::Return) { self.ret(at) } else { self.set_word(words, 0, at) }
        }
        NO_VALUE
    }

    // -------------------------------------------- Places

    /// Type of a node. For a reference, of what it refers to: references are used
    /// as values only where Rust looks through them.
    fn ty(&self, id: u32) -> Tv {
        let t = self.c.ty(id);
        match self.tt.get(t) { Some(Def { kind: Kind::Ref | Kind::RefMut, elem, .. }) => self.c.vars.settle(elem), _ => t }
    }
    fn is_text(&self, t: Tv) -> bool { matches!(self.tt.kind(t), Some(Kind::Str | Kind::RefStr | Kind::String)) }
    /// The same for one that is a number or bool, or never has a value.
    fn scalar(&self, id: u32) -> Ty { match self.ty(id) { t if is_single(t) => machine(t), _ => Ty::Unit } }
    fn layout(&self, t: Tv) -> Layout {
        let t = self.c.vars.settle(t);
        if self.tt.is_compound(t) { self.shape(t).layout } else { self.tt.layout(&self.c.vars, t) }
    }
    /// How a struct, enum, tuple or the like lies in memory.
    fn shape(&self, t: Tv) -> Rc<Shape> {
        let t = self.c.vars.settle(t);
        let shape = if let Some(s) = self.tt.as_struct(t) { self.tt.shape_of(&self.c.vars, s) } else { self.compound_shape(t) };
        self.mixes.set(self.mixes.get() | shape.mixed);
        shape
    }
    fn compound_shape(&self, t: Tv) -> Rc<Shape> {
        if t >= DEF && let Some(Some(s)) = self.tt.shapes.borrow().get((t - DEF) as usize) { return s.clone() }
        // Something in it was open once. Now it is clear.
        if let Some(s) = self.shapes.borrow().iter().find(|s| s.0 == t) { return s.1.clone() }
        let new = self.tt.get(t).and_then(|d| self.tt.compound_shape(&self.c.vars, t, d)).unwrap_or_else(|| Rc::new(self.tt.no_shape(&self.c.vars, t)));
        self.shapes.borrow_mut().push((t, new.clone()));
        new
    }

    fn new_slot(&mut self, t: Tv) -> Place {
        let l = self.layout(t);
        if l.scalars == 0 { return Place::Zero }
        self.slots.push(Slot { size: l.size as u32, align: l.align });
        Place::Slot(SlotId(self.slots.len() as u32 - 1), 0)
    }
    fn scalars(&self, t: Tv) -> Vec<(Ty, u32)> {
        let mut list = Vec::new();
        self.is_mixed(t);
        self.tt.scalars(&self.c.vars, t, 0, &mut list);
        list
    }
    fn new_locals(&mut self, t: Tv) -> Place {
        let first = self.locals.len() as u32;
        for (ty, _) in self.scalars(t) { self.new_local(ty); }
        Place::Locals(first)
    }
    /// A place for a variable or temporary value. `mem`: it must have an address.
    fn new_place(&mut self, t: Tv, mem: bool) -> Place {
        if is_single(t) && !mem { return if t == UNIT { Place::Zero } else { Place::Locals(self.new_local(machine(t)).0) } }
        match self.layout(t).scalars {
            0 => Place::Zero,
            // What changes behind a `&` is lent by its address, never as a copy.
            n if n <= SHORT && !mem && !(n > BY_SCALARS && self.is_loose(t)) && !self.tt.holds_cell(&self.c.vars, t) => self.new_locals(t),
            _ => self.new_slot(t),
        }
    }
    /// Do different scalars lie at the same bytes in it? Then it is copied by its bytes in memory.
    fn is_mixed(&self, t: Tv) -> bool { let is = self.tt.mixed(&self.c.vars, t); self.mixes.set(self.mixes.get() | is); is }
    /// May it have scalars that are unset? They cannot be read one by one. See `set_way`.
    fn is_loose(&self, t: Tv) -> bool {
        let t = self.c.vars.settle(t);
        if t < STRUCT || self.layout(t).scalars <= BY_SCALARS || t >= DEF && !self.tt.is_compound(t) {
            return self.tt.get(t).is_some_and(|d| d.kind == Kind::Array && self.is_loose(d.elem));
        }
        let shape = self.shape(t);
        shape.varies() || shape.parts.iter().any(|p| self.is_loose(p.ty))
    }
    /// The locals of a parameter. `whole`: it is passed by address.
    fn param(&mut self, t: Tv, whole: bool) -> Place {
        if is_single(t) { return self.new_place(t, false) }
        if whole { return Place::Ptr(self.new_local(Ty::Usize), 0) }
        match self.tt.get(t) {
            Some(_) if self.tt.is_ref(t) => {
                let p = Place::Ptr(self.new_local(Ty::Usize), 0);
                if self.is_wide(t) { self.new_local(Ty::Usize); }
                p
            }
            // It comes in registers. `settle_in` moves it if it needs an address.
            _ if self.layout(t).scalars == 0 => Place::Zero,
            _ => self.new_locals(t),
        }
    }

    /// The part of a place that is `bytes`, or `scalars`, further on.
    fn part(p: Place, bytes: u32, scalars: u32) -> Place {
        match p {
            Place::Zero => p,
            Place::Locals(l) => Place::Locals(l + scalars),
            Place::Slot(s, o) => Place::Slot(s, o + bytes),
            Place::Ptr(l, o) => Place::Ptr(l, o + bytes),
            Place::Val(v, o) => Place::Val(v, o + bytes),
        }
    }
    /// A part of a struct, tuple or the like, and its type. If that is a reference, this is
    /// where the reference is.
    fn field(&self, p: Place, t: Tv, i: u32) -> (Place, Tv) {
        let shape = self.shape(t);
        let Some(f) = shape.parts.get(i as usize) else { return (p, UNIT) };
        // One without scalars may stand where the locals end.
        (if matches!(p, Place::Locals(_)) && (f.ty >= PRIMS && self.layout(f.ty).scalars == 0 || f.ty == UNIT) { Place::Zero } else { Self::part(p, f.off, f.scalar) }, f.ty)
    }
    fn element(p: Place, e: Layout, i: u64) -> Place {
        if e.scalars == 0 && matches!(p, Place::Locals(_)) { return Place::Zero }
        Self::part(p, (i * e.size) as u32, (i * e.scalars) as u32)
    }

    /// Address and offset of a place in memory.
    fn base(&mut self, p: Place) -> (Value, u32) {
        match p {
            Place::Slot(s, o) => (self.emit(Inst::SlotAddr(s)), o),
            Place::Ptr(l, o) => (self.emit(Inst::Get(l)), o),
            Place::Val(v, o) => (v, o),
            // Nothing is ever read from or written to the address of nothing.
            Place::Zero => (self.constant(Ty::Usize, 16), 0),
            Place::Locals(_) if self.dead => (NO_VALUE, 0),
            Place::Locals(_) => panic!("internal compiler error: live place {p:?} has no address (function line {})", self.fn_line),
        }
    }
    fn address(&mut self, p: Place) -> Value {
        let (a, off) = self.base(p);
        if off == 0 { return a }
        let b = self.constant(Ty::Usize, off as u64);
        self.plain(BinOp::Add, Ty::Usize, a, b)
    }
    /// The same place, for several uses in this block.
    fn once(&mut self, p: Place) -> Place {
        if !matches!(p, Place::Slot(..)) { return p }
        let (a, off) = self.base(p);
        Place::Val(a, off)
    }
    /// An operation that cannot panic.
    fn plain(&mut self, op: BinOp, ty: Ty, a: Value, b: Value) -> Value {
        self.emit(Inst::Bin { op, ty, a, b, trap: false, pos: Pos::default() })
    }
    fn load(&mut self, p: Place, ty: Ty) -> Value {
        match p {
            _ if ty == Ty::Unit => NO_VALUE,
            Place::Zero => NO_VALUE,
            // It also says which variant something is.
            Place::Locals(l) if ty == Ty::Bool && self.is_wider(l) => {
                let (a, b) = (self.emit(Inst::Get(Local(l))), self.constant(Ty::U8, 0));
                self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U8, a, b })
            }
            Place::Locals(l) => self.emit(Inst::Get(Local(l))),
            _ => { let (addr, off) = self.base(p); self.emit(Inst::Load { ty, addr, off: off as i32 }) }
        }
    }
    fn store(&mut self, p: Place, ty: Ty, a: Value) {
        match p {
            _ if ty == Ty::Unit => {}
            Place::Zero => {}
            Place::Locals(l) if ty == Ty::Bool && self.is_wider(l) => { let a = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U8, a }); self.emit(Inst::Set(Local(l), a)); }
            Place::Locals(l) => { self.emit(Inst::Set(Local(l), a)); }
            _ => { let (addr, off) = self.base(p); self.emit(Inst::Store { ty, addr, off: off as i32, a }); }
        }
    }

    /// Is this local for a bool one that can be more than that? Where a type was not complete yet, there may be none: then
    /// all of this is done again.
    fn is_wider(&self, l: u32) -> bool { debug_assert!(self.dead || (l as usize) < self.locals.len() || crate::types::was_missed()); !self.dead && self.locals.get(l as usize) == Some(&Ty::U8) }

    /// Copy a value of type `t`. The places are the same or do not overlap.
    fn copy(&mut self, from: Place, to: Place, t: Tv) {
        let l = self.layout(t);
        if self.dead || l.scalars == 0 || from == to { return }
        if is_single(t) {
            let v = self.load(from, machine(t));
            return self.store(to, machine(t), v);
        }
        let split = matches!(from, Place::Locals(_)) || matches!(to, Place::Locals(_));
        if !split && (l.scalars > BY_SCALARS || l.scalars > 1 && self.is_mixed(t)) {
            let (to, from) = (self.address(to), self.address(from));
            self.emit(Inst::Copy { to, from, size: l.size as u32, align: l.align });
            return;
        }
        for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() {
            let v = self.load(Self::part(from, off, i as u32), ty);
            self.store(Self::part(to, off, i as u32), ty, v);
        }
        if self.is_mixed(t) && !matches!(to, Place::Locals(_) | Place::Zero) { self.uncover(from, to, t, None) }
    }

    /// Make a place usable after expressions with these flags.
    fn stable(&mut self, p: Place, later: u8) -> Place {
        let p = match p { Place::Ptr(l, off) if later & ASG != 0 && self.vary.contains(&l.0) => Place::Val(self.emit(Inst::Get(l)), off), p => p };
        let Place::Val(v, off) = p else { return p };
        if later & CF == 0 || self.dead { return p }
        let l = self.new_local(Ty::Usize);
        self.emit(Inst::Set(l, v));
        self.leads_as(v, l);
        Place::Ptr(l, off)
    }

    /// One of the words of a String, vector or `&str`.
    fn word(&mut self, p: Place, i: u32) -> Value { self.load(Self::part(p, 8 * i, i), Ty::Usize) }
    fn set_word(&mut self, p: Place, i: u32, v: Value) { self.store(Self::part(p, 8 * i, i), Ty::Usize, v) }

    /// Is it a slice, of which there is no value to go through?
    fn is_list(&self, id: u32) -> bool { self.tt.kind(self.ty(id)) == Some(Kind::Slice) }
    fn is_place(&self, id: u32) -> bool { matches!(self.p.nodes[id as usize].kind, K::Path | K::Field | K::Index | K::Deref) }

    /// Is it a variable, or a field of what one leads to?
    fn is_path(&self, id: u32) -> bool {
        let n = self.p.nodes[id as usize];
        n.kind == K::Path || matches!(n.kind, K::Field | K::Deref) && self.is_path(n.a)
    }

    /// Where the value of an expression is, looking through references. If it is not a
    /// place, it gets one, and with `mem` one that has an address.
    fn place(&mut self, id: u32, mem: bool) -> Place {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Path => match self.homes[n.c as usize] { p @ Place::Ptr(_, 0) => p, p => self.led(p, self.c.ty(id)) },
            K::Ref => self.raw_place(n.a, mem),
            K::Deref | K::Field | K::Index => { let p = self.raw_place(id, mem); self.led(p, self.c.ty(id)) }
            K::Table if n.op == 1 => { let p = self.table(id); self.led(p, self.c.ty(id)) }
            _ if let Some(p) = self.constant_place(id, mem) => self.led(p, self.c.ty(id)),
            _ => {
                let t = self.c.ty(id);
                if self.tt.is_ref(t) {
                    // A call returning a slice or a trait object needs both
                    // words even if only its address will be used. Requesting
                    // one word here makes reference() ask for this place again.
                    if self.is_wide(t) { return self.view(id).at }
                    let l = self.new_local(Ty::Usize);
                    self.expr(id, To::Ref(Place::Locals(l.0), false));
                    return Place::Ptr(l, 0);
                }
                // A generated Deref call may need its own temporary before
                // evaluating the owner whose lifetime the borrow extends.
                let lasts = self.lasting == id;
                if lasts { self.lasting = NONE }
                let p = self.new_place(t, mem);
                self.expr_into(id, p, t);
                self.own_temporary(p, t, lasts);
                p
            }
        }
    }

    /// The place of something that is only looked at where it is, so that nothing is moved out of it.
    fn lent(&mut self, id: u32, mem: bool) -> Place {
        self.borrowed = whole_of(&self.p, id);
        self.place(id, mem)
    }

    fn raw_field(&mut self, n: Node, mem: bool) -> Place {
        let t = self.ty(n.a);
        if n.b == BOXED && self.tt.boxed(t).is_some() {
            let p = self.place(n.a, false);
            // One to a `dyn`, slice or text has the two words of a reference to that.
            if self.tt.boxed(t).is_some_and(|t| self.tt.is_unsized(t)) { return p }
            let to = if let Place::Locals(l) = p { Place::Ptr(Local(l), 0) } else { Place::Val(self.word(p, 0), 0) };
            self.leads(p, to);
            return to;
        }
        let base = self.place(n.a, mem);
        self.field(base, t, n.b).0
    }
    /// The same for something that is a place, without looking through the last reference.
    fn raw_place(&mut self, id: u32, mem: bool) -> Place {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Path => self.own_place(self.homes[n.c as usize], self.c.ty(id)),
            K::Field => self.raw_field(n, mem),
            K::Deref => self.place(n.a, mem),
            K::Index => self.index(n, mem),
            _ if let Some(p) = self.constant_place(id, mem) => p,
            // Also the two words of a part of a text, as in `&&s[1..]`.
            _ if self.tt.is_ref(self.c.ty(id)) || matches!(n.kind, K::Ref | K::Part) && self.c.ty(id) == REF_STR => {
                let t = self.c.ty(id);
                let p = self.new_place(t, mem);
                self.expr_into(id, p, t);
                p
            }
            _ => self.place(id, mem),
        }
    }

    fn index(&mut self, n: Node, mem: bool) -> Place {
        let known = known_index(self.p.nodes[n.b as usize]);
        let t = self.ty(n.a);
        let Some(d) = self.tt.get(t) else { return Place::Zero };
        let e = self.layout(d.elem);
        let direct = matches!(d.kind, Kind::Array | Kind::Slice);
        // `r[{ r = other; 0 }]` looks into `other`, unless it is a call of `Index`.
        let first = if direct && self.flags(n.b) & ASG != 0 && self.is_path(n.a) { Some(self.expr(n.b, To::Value)) } else { None };
        let list = if d.kind == Kind::Array { View { at: self.place(n.a, mem || known.is_none()), len: Length::Known(d.len) } } else { self.view(n.a) };
        let list = if first.is_none() { self.steady(list, self.flags(n.b)) } else { list };
        if let Some(i) = known && d.kind == Kind::Array && i < d.len { return Self::element(list.at, e, i) }
        let index = match (known, first) { (Some(i), _) => self.constant(Ty::Usize, i), (_, Some(v)) => v, _ => self.expr(n.b, To::Value) };
        let len = self.length(list.len);
        let pos = self.pos(if direct { self.p.place(n.start, n.end) } else { self.p.name_place(self.p.bracket(n), n.end) });
        self.emit(Inst::Bounds { index, len, pos });
        if known.is_some() && d.kind == Kind::Array {
            self.end(Term::Unreachable);
            return Place::Zero;
        }
        self.scaled(list.at, index, e)
    }

    /// The elements of a list, or bytes of a text, or what a reference to one leads to.
    fn view(&mut self, id: u32) -> View {
        let n = self.p.nodes[id as usize];
        let t = self.ty(id);
        match n.kind {
            K::Ref => self.view(n.a),
            K::Deref if !self.tt.is_ref(self.c.ty(id)) => self.view(n.a),
            K::Part => self.cut(n),
            K::Object => self.object_view(n, t),
            K::Table if self.tt.is_unsized(t) => { let p = self.table(id); self.words_at(p) }
            K::Str => {
                let len = self.p.strs[n.a as usize].len() as u64;
                View { at: Place::Val(self.emit(Inst::StrAddr(n.a)), 0), len: Length::Known(len) }
            }
            K::Method if n.op < method::BY_VALUE && (self.tt.is_ref(self.c.ty(id)) || t == REF_STR) && !self.delivers(n) => self.part_by_method(n),
            K::Path if self.tt.is_unsized(t) => match self.homes[n.c as usize] {
                at @ Place::Ptr(l, 0) => View { at, len: Length::Local(Local(l.0 + 1)) },
                p => self.words_at(p),
            },
            K::Field | K::Deref | K::Index if self.tt.is_unsized(t) => { let p = self.raw_place(id, false); self.words_at(p) }
            // A `&v` at the end of a block leads straight to the elements too: `v` may be in locals.
            _ if self.tt.is_unsized(t) || matches!(n.kind, K::Block | K::If | K::Loop | K::Match) && self.tt.is_ref(self.c.ty(id)) => {
                let (at, len) = (self.new_local(Ty::Usize), self.new_local(Ty::Usize));
                self.expr(id, To::Ref(Place::Locals(at.0), true));
                View { at: Place::Ptr(at, 0), len: Length::Local(len) }
            }
            _ => {
                let array = self.tt.kind(t) == Some(Kind::Array);
                let p = self.lent(id, array);
                self.view_at(p, t)
            }
        }
    }
    /// What the address and length at `p` say.
    fn words_at(&mut self, p: Place) -> View {
        match p {
            Place::Locals(l) => View { at: Place::Ptr(Local(l), 0), len: Length::Local(Local(l + 1)) },
            _ => View { at: Place::Val(self.word(p, 0), 0), len: Length::Val(self.word(p, 1)) },
        }
    }
    /// The same for the array, vector or text of type `t` at `p`.
    fn view_at(&mut self, p: Place, t: Tv) -> View {
        match self.tt.get(t) {
            Some(d) if d.kind == Kind::Array => View { at: self.in_memory(p, t), len: Length::Known(d.len) },
            Some(_) if self.is_wide(t) => self.words_at(p),
            Some(_) => match p {
                Place::Locals(l) => View { at: Place::Ptr(Local(l), 0), len: Length::Local(Local(l + 2)) },
                _ => View { at: Place::Val(self.word(p, 0), 0), len: Length::Val(self.word(p, 2)) },
            },
            None => View { at: Place::Zero, len: Length::Known(0) },
        }
    }
    /// Make it usable after expressions with these flags.
    fn steady(&mut self, mut v: View, later: u8) -> View {
        // The variable may get another text while this one is still in use.
        if later & ASG != 0 && let (Place::Ptr(at, off), Length::Local(len)) = (v.at, v.len) {
            v = View { at: Place::Val(self.emit(Inst::Get(at)), off), len: Length::Val(self.emit(Inst::Get(len))) };
        }
        let len = match v.len {
            Length::Val(n) if later & CF != 0 => match self.keep_as(n, Ty::Usize) { Held::Local(l) => Length::Local(l), _ => v.len },
            len => len,
        };
        View { at: self.stable(v.at, later), len }
    }
    fn length(&mut self, l: Length) -> Value {
        match l { Length::Known(n) => self.constant(Ty::Usize, n), Length::Local(l) => self.emit(Inst::Get(l)), Length::Val(v) => v }
    }
    /// Address and length as arguments.
    fn both(&mut self, v: View) -> [Value; 2] { [self.address(v.at), self.length(v.len)] }
    /// A place in memory with this value, for looking at it only.
    fn in_memory(&mut self, p: Place, t: Tv) -> Place {
        let Place::Locals(l) = p else { return p };
        let slot = match self.lent.iter().find(|s| s.0 == l && s.1 == t) {
            Some(s) => s.2,
            None => { let slot = self.new_slot(t); self.lent.push((l, t, slot)); slot }
        };
        self.copy(p, slot, t);
        slot
    }

    /// Element number `index` of the array at `base`.
    fn scaled(&mut self, base: Place, index: Value, e: Layout) -> Place {
        if e.scalars == 0 { return Place::Zero }
        let (addr, off) = self.base(base);
        let by = if e.size == 1 { index } else {
            let size = self.constant(Ty::Usize, e.size);
            self.plain(BinOp::Mul, Ty::Usize, index, size)
        };
        Place::Val(self.plain(BinOp::Add, Ty::Usize, addr, by), off)
    }

    // -------------------------------------------- Structs and arrays

    /// Evaluate an expression of type `t` into a place that it does not mention.
    fn expr_into(&mut self, id: u32, to: Place, t: Tv) {
        match to {
            // Nobody wants it: a part of a value that is only made.
            Place::Zero => { self.expr(id, To::Nowhere); }
            _ if self.is_reference(t) => { let to = self.stable(to, self.flags(id)); self.expr(id, To::Ref(to, self.is_wide(t))); }
            Place::Locals(l) if is_single(t) && !(t == BOOL && self.is_wider(l)) => { self.expr(id, To::Local(Local(l))); }
            _ => {
                let to = self.stable(to, self.flags(id));
                if !is_single(t) { self.expr(id, To::Place(to)); return }
                let v = self.expr(id, To::Value);
                self.store(to, machine(t), v);
            }
        }
    }

    /// A place to write a struct or array to that should go to `to`.
    fn target(&mut self, to: To, t: Tv) -> Place {
        match to {
            To::Place(p) | To::Ref(p, _) => p,
            To::Return if self.outcome.is_some() || self.layout(t).scalars > 1 => self.ret_to,
            _ => self.new_place(t, false),
        }
    }
    /// The struct or array at `p`, the `target` for `to`, is complete.
    fn landed(&mut self, p: Place, t: Tv, to: To) {
        if matches!(to, To::Nowhere) { self.own_temporary(p, t, false) }
        if !matches!(to, To::Return) { return }
        let v = if self.outcome.is_none() && self.layout(t).scalars == 1 { let ty = self.one_scalar(t); self.load(p, ty) } else { NO_VALUE };
        self.ret(v);
    }
    fn one_scalar(&self, t: Tv) -> Ty { if is_single(t) { machine(t) } else { self.scalars(t).first().map_or(Ty::Unit, |s| s.0) } }
    /// Copy a struct, array or the like to where it should go. `moved`: it is no longer
    /// where it was.
    fn deliver(&mut self, from: Place, t: Tv, to: To, moved: bool) -> Value {
        let p = self.target(to, t);
        self.copy(from, p, t);
        if moved { self.forget(from, t) }
        self.landed(p, t, to);
        NO_VALUE
    }
    /// A value that is about to be given away, evaluated before expressions with the
    /// flags `later`. `mem`: it needs an address, and the taker may change it.
    fn given(&mut self, id: u32, t: Tv, later: u8, mem: bool) -> Gift {
        let later = if self.cleanup { later | JUMP } else { later };
        let (owns, mut from) = (self.tt.owns(&self.c.vars, t), None);
        // Where a `&mut` leads is not where it is itself. What a later expression may leave behind is taken out now.
        if self.is_place(id) && later & ASG == 0 && !(owns && later & JUMP != 0) && !self.tt.is_ref(t) && (t != REF_STR || self.c.ty(id) == t) && (!mem || !self.tt.is_copy(&self.c.vars, t)) {
            let at = self.place(id, false);
            if !mem || !matches!(at, Place::Locals(_)) { return Gift { at: self.stable(at, later), t, forget: owns, flight: false, moved_id: if owns { id } else { NONE } } }
            from = Some(at);
        }
        let at = self.new_place(t, mem);
        if let Some(from) = from {
            if self.cuts.is_some() { self.cut_moved(id) }
            self.hand(from, t, To::Place(at), true);
        } else { self.expr_into(id, at, t) }
        let flight = owns && later & JUMP != 0;
        if flight { self.own_part(at, t) }
        Gift { at, t, forget: false, flight, moved_id: NONE }
    }
    fn taken(&mut self, g: Gift) {
        if g.forget {
            self.forget(g.at, g.t);
            if self.cuts.is_some() && g.moved_id != NONE { self.cut_moved(g.moved_id) }
        }
        if g.flight { self.disown(g.at) }
    }

    /// A struct literal, tuple or variant, `[a, b]` or `[a; n]`, or the same of `vec!`.
    fn build(&mut self, id: u32, n: Node, to: To) {
        let t = self.c.ty(id);
        if matches!(to, To::Nowhere) && self.tt.owns(&self.c.vars, t) { self.place(id, false); return }
        // If a later part leaves the function or loop, the earlier ones are freed. A value
        // that it takes along may go where this one should.
        let (jumps, mut parts) = (self.cleanup || self.flags(id) & JUMP != 0, vec![]);
        let aside = jumps && self.tt.owns(&self.c.vars, t);
        let p = if matches!(to, To::Nowhere) { Place::Zero } else if aside { self.new_place(t, false) } else { self.target(to, t) };
        let p = self.stable(p, n.flags | self.assume | if jumps { CF } else { 0 });
        match n.kind {
            K::Struct | K::Tuple | K::Variant | K::Nothing | K::Closure => {
                let shape = self.shape(t);
                let way = match n.kind { K::Nothing => 0, K::Tuple | K::Closure => NONE, _ => n.c };
                if way != NONE { self.set_way(p, t, way) } else { self.set_mark(p, &shape) }
                let first = if way == NONE { 0 } else { shape.ways[way as usize].0 };
                for i in 0..if n.kind == K::Nothing { 0 } else { n.b } {
                    let (k, e) = if n.kind == K::Struct {
                        let at = n.a as usize + NAME + i as usize * 4;
                        (self.p.extra[at + 2], self.p.extra[at + 3])
                    } else { (first + i, self.p.extra[(n.a + i) as usize]) };
                    let (part, t) = self.field(p, t, k);
                    self.expr_into(e, part, t);
                    if jumps && t >= STRUCT { self.own_part(part, t); parts.push(part) }
                }
                if n.kind == K::Struct && n.op & REST != 0 { self.other_fields(n, p, t, shape.parts.len() as u32) }
                if n.kind == K::Variant { self.vouch(p, &shape, way) }
            }
            // A pointer coerced to a less general signature keeps its address.
            K::Point if self.tt.is_pointer(self.c.ty(n.a)) => self.expr_into(n.a, p, t),
            K::Point => {
                self.expr(n.a, To::Nowhere);
                let of = self.c.vars.settle(self.c.ty(n.a));
                let Some(sym) = self.tt.as_struct(of).map(|s| s.sym) else { return };
                let sym = self.c.inner.iter().find(|i| i.named && self.c.vars.settle(i.ty) == of).and_then(|i| i.direct).unwrap_or(sym);
                self.c.callees.add(sym);
                let (part, v) = (self.field(p, t, 0).0, self.emit(Inst::FnAddr(sym)));
                self.store(part, Ty::Usize, v);
            }
            K::Object => self.object_box(n, p, t),
            _ if n.op == VEC => self.build_vector(n, p, t),
            K::Array => {
                let Some(d) = self.tt.get(t) else { return };
                let (e, elem) = (self.layout(d.elem), self.c.vars.settle(d.elem));
                for i in 0..n.b {
                    let part = Self::element(p, e, i as u64);
                    self.expr_into(self.p.extra[(n.a + i) as usize], part, elem);
                    if jumps && elem >= STRUCT { self.own_part(part, elem); parts.push(part) }
                }
            }
            _ => {
                let Some(d) = self.tt.get(t) else { return };
                self.fill(n.a, p, d);
            }
        }
        for p in parts { self.disown(p) }
        if aside { self.deliver(p, t, to, false); } else { self.landed(p, t, to) }
    }

    /// Take the fields of the struct at `p` that its literal does not give from what is after `..`.
    #[inline(never)]
    fn other_fields(&mut self, n: Node, p: Place, t: Tv, count: u32) {
        let Some((rest, fields)) = self.p.rest_of(n, count) else { return };
        let from = self.place(rest, false);
        let from = self.stable(from, CF);
        for k in fields {
            let ((from, t), (part, _)) = (self.field(from, t, k), self.field(p, t, k));
            match part {
                Place::Zero => {}
                Place::Locals(l) if is_single(t) && t != BOOL => { self.hand(from, t, To::Local(Local(l)), true); }
                _ if is_single(t) => { let v = self.load(from, machine(t)); self.store(part, machine(t), v) }
                _ if self.is_reference(t) => { self.hand(from, t, To::Ref(part, self.is_wide(t)), true); }
                _ => { self.hand(from, t, To::Place(part), true); }
            }
        }
    }
    /// Fill the array at `p` with a value, which is evaluated once, even for no elements.
    fn fill(&mut self, id: u32, p: Place, d: Def) {
        let (e, elem) = (self.layout(d.elem), self.c.vars.settle(d.elem));
        if d.len == 0 && self.tt.owns(&self.c.vars, elem) { return self.fill_none(id, elem) }
        if p == Place::Zero || d.len == 0 { self.expr(id, To::Nowhere); return }
        let size = d.len * e.size;
        if !matches!(p, Place::Locals(_)) && size > 64 && self.is_zero(id) {
            let zero = self.constant(Ty::I32, 0);
            return self.memset(p, zero, size);
        }
        if !is_single(elem) {
            // Copy the first element to the others.
            let first = Self::element(p, e, 0);
            self.expr_into(id, first, elem);
            if e.size == 0 { return }
            if d.len * e.scalars <= SHORT {
                for i in 1..d.len { self.copy(first, Self::element(p, e, i), elem) }
            } else {
                self.repeat(1, d.len, |l, i| { let to = l.scaled(p, i, e); l.copy(first, to, elem) });
            }
            return;
        }
        let ty = machine(elem);
        let v = self.expr(id, To::Value);
        if d.len <= SHORT {
            for i in 0..d.len { self.store(Self::element(p, e, i), ty, v) }
        } else if e.size == 1 {
            let byte = self.emit(Inst::Cast { from: ty, to: Ty::I32, a: v });
            self.memset(p, byte, size);
        } else {
            let v = self.keep_as(v, ty);
            self.repeat(0, d.len, |l, i| { let to = l.scaled(p, i, e); let v = l.take(v); l.store(to, ty, v) });
        }
    }
    /// The value for an array of no elements is dropped at once. That of a constant is not even made.
    #[inline(never)]
    fn fill_none(&mut self, id: u32, t: Tv) {
        if let K::Table | K::Long = self.p.nodes[id as usize].kind { return }
        let at = self.new_place(t, false);
        self.expr_into(id, at, t);
        self.drop_value(at, t);
    }
    fn memset(&mut self, p: Place, byte: Value, size: u64) {
        let addr = self.address(p);
        let size = self.constant(Ty::Usize, size);
        self.emit(Inst::CallC { f: CFn::Memset, args: vec![addr, byte, size] });
    }
    /// Is every byte of this value zero?
    fn is_zero(&self, id: u32) -> bool {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Lit | K::Const => self.p.lit_value(n) == 0,
            K::Float | K::Number => n.a | n.b == 0,
            K::Bool => n.a == 0,
            K::Repeat => n.op != VEC && self.is_zero(n.a),
            _ => false,
        }
    }

    /// `body` for every index from `from` to `to`, of which there is at least one.
    fn repeat(&mut self, from: u64, to: u64, body: impl FnOnce(&mut Self, Value)) {
        let i = self.new_local(Ty::Usize);
        let v = self.constant(Ty::Usize, from);
        self.emit(Inst::Set(i, v));
        let (head, exit) = (self.label(), self.label());
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let v = self.emit(Inst::Get(i));
        body(self, v);
        let (a, b) = (self.emit(Inst::Get(i)), self.constant(Ty::Usize, 1));
        let v = self.plain(BinOp::Add, Ty::Usize, a, b);
        self.emit(Inst::Set(i, v));
        let b = self.constant(Ty::Usize, to);
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: v, b });
        self.end(Term::Branch { cond, then: head, els: exit });
        self.depth -= 1;
        self.place_label(exit);
    }

    /// Can finding this place or value change nothing else?
    fn is_still(&self, id: u32) -> bool {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Path | K::Lit | K::Const | K::Number => true,
            K::Field | K::Deref | K::Cast => self.is_still(n.a),
            K::Index | K::Bin => self.is_still(n.a) && self.is_still(n.b),
            _ => false,
        }
    }
    fn assign(&mut self, n: Node) {
        let target = self.p.nodes[n.a as usize];
        // Let a variable refer to something else.
        if self.tt.is_ref(self.c.ty(n.a)) { let to = self.raw_place(n.a, false); return self.expr_into(n.b, to, self.c.ty(n.a)) }
        let t = self.ty(n.a);
        if is_single(t) {
            if target.kind == K::Path && let home @ (Place::Zero | Place::Locals(_)) = self.homes[target.c as usize] {
                return self.expr_into(n.b, home, t);
            }
            let held = self.hold(n.b, self.flags(n.a));
            let to = self.place(n.a, false);
            let v = self.take(held);
            return self.store(to, machine(t), v);
        }
        if self.tt.owns(&self.c.vars, t) {
            // What was there is freed once the new value is complete.
            let temp = self.new_place(t, false);
            self.expr_into(n.b, temp, t);
            let flight = self.cleanup || self.flags(n.a) & JUMP != 0;
            if flight { self.own_part(temp, t) }
            let to = self.place(n.a, false);
            let to = self.stable(to, CF);
            // If dropping the old value panics, Rust installs the replacement
            // before outer cleanup observes the destination.
            if self.cleanup {
                self.disown(temp);
                self.own_what(What::CopyBack(temp, to, t));
            }
            self.drop_place(n.a, to, t);
            if self.cleanup { self.drops.pop(); }
            self.copy(temp, to, t);
            if flight && !self.cleanup { self.disown(temp) }
            return self.alive(to);
        }
        // The right side runs first, and may read what is assigned to.
        if self.is_place(n.b) && self.is_still(n.a) && (t != REF_STR || self.c.ty(n.b) == t) {
            let from = self.place(n.b, false);
            let to = self.place(n.a, false);
            return self.copy(from, to, t);
        }
        let mut root = n.a;
        // Finding a fixed place has no effect and cannot panic.
        let mut fixed = true;
        while let K::Field | K::Index | K::Deref = self.p.nodes[root as usize].kind {
            let m = self.p.nodes[root as usize];
            fixed &= m.kind != K::Index || known_index(self.p.nodes[m.b as usize])
                .is_some_and(|i| self.tt.get(self.ty(m.a)).is_some_and(|d| d.kind == Kind::Array && i < d.len));
            root = m.a;
        }
        fixed &= self.p.nodes[root as usize].kind == K::Path;
        let root = self.p.nodes[root as usize].c;
        // The value is put together in its place only if nothing in it can read what is there:
        // not by name, and not through a reference, which may have been made long before.
        // Everything on the right side comes after the left side.
        let free = |l: &Self| {
            let (of, right) = (&l.p.nodes[n.a as usize + 1..=n.b as usize], l.p.nodes[n.b as usize]);
            let deaf = |m: &Node| m.kind != K::Path || m.c != root && !l.tt.holds(&l.c.vars, l.c.vars.settle(l.c.decls[m.c as usize].ty));
            // Where the checker put something around an expression, that expression has moved to the end.
            let (first, all) = (l.c.parsed, l.p.nodes.len() as u32);
            let moved = |x: u32| (first..all).contains(&x);
            of.iter().all(deaf) && (!of.iter().any(|m| moved(m.a) || moved(m.b) || moved(m.c)) || {
                let (start, end) = (right.start, right.end);
                l.p.nodes[first as usize..].iter().filter(|m| m.start >= start && m.end <= end).all(deaf)
            })
        };
        if fixed && self.flags(n.b) & JUMP == 0 && free(self) {
            let to = self.place(n.a, false);
            return self.expr_into(n.b, to, t);
        }
        let temp = self.new_place(t, false);
        self.expr_into(n.b, temp, t);
        let to = self.place(n.a, false);
        self.copy(temp, to, t);
    }

    // -------------------------------------------- Operators

    /// Evaluate the right operand of `op`. Shift amounts become U64.
    fn right(&mut self, op: u8, id: u32) -> Value {
        if op != 8 && op != 9 { return self.expr(id, To::Value) }
        let n = self.p.nodes[id as usize];
        if matches!(n.kind, K::Lit) {
            let v = self.p.lit_value(n);
            return self.constant(Ty::U64, (v as u64) | if v >> 64 != 0 { 1u64 << 63 } else { 0 });
        }
        if is_128_ty(self.ty(id)) {
            let p = self.eval128(id);
            let (lo, hi) = self.load128(p);
            let z = self.constant(Ty::U64, 0);
            let nz = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U64, a: hi, b: z });
            let nzu = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: nz });
            let s63 = self.constant(Ty::U64, 63);
            let flag = self.plain(BinOp::Shl, Ty::U64, nzu, s63);
            return self.plain(BinOp::Or, Ty::U64, lo, flag);
        }
        let a = self.expr(id, To::Value);
        let from = self.scalar(id);
        if from == Ty::U64 { a } else { self.emit(Inst::Cast { from, to: Ty::U64, a }) }
    }

    /// One arithmetic operation or comparison on operands from `expr` and `right`.
    fn arith(&mut self, op: u8, lhs: u32, a: Value, b: Value, at: u32) -> Value {
        let ty = self.scalar(lhs);
        if op >= CMP { return self.emit(Inst::Cmp { op: CMPS[(op - CMP) as usize], ty, a, b }) }
        let op = BIN[op as usize];
        let trap = !ty.is_float() && !matches!(op, BinOp::And | BinOp::Or | BinOp::Xor) && !self.sigs.is_library();
        let pos = if trap { self.pos(at) } else { Pos::default() };
        self.emit(Inst::Bin { op, ty, a, b, trap, pos })
    }

    fn binary(&mut self, id: u32) -> Value {
        let base = self.spine.len();
        let mut n = id;
        while self.p.nodes[n as usize].kind == K::Bin && !is_128_ty(self.ty(self.p.nodes[n as usize].a)) {
            self.spine.push(n);
            n = self.p.nodes[n as usize].a;
        }
        let next_flags = |l: &Self| l.spine.last().map_or(0, |&m| l.flags(l.p.nodes[m as usize].b));
        let mut held = self.hold(n, next_flags(self));
        loop {
            let Some(m) = self.spine.pop() else { return NO_VALUE };
            let node = self.p.nodes[m as usize];
            let b = self.right(node.op, node.b);
            let a = self.take(held);
            let v = self.arith(node.op, node.a, a, b, self.p.place(node.start, node.end));
            if self.spine.len() == base { return v }
            held = self.keep(v, m, next_flags(self));
        }
    }

    // -------------------------------------------- Calls

    fn method(&mut self, id: u32, n: Node, to: To) -> Value {
        if n.op >= method::BY_VALUE { return self.call(SymId(self.p.extra[n.b as usize - 1]), Some(n.a), n, to) }
        if n.op > method::LOG10 { return self.builtin(id, n, to) }
        if n.op < method::WRAPPING && is_128_ty(self.ty(n.a)) { return self.int_method128(id, n, to) }
        let ty = self.scalar(n.a);
        let args = |l: &mut Self| {
            let b = l.p.extra[n.b as usize];
            let held = l.hold(n.a, l.flags(b));
            let b = l.expr(b, To::Value);
            (l.take(held), b)
        };
        let v = match n.op {
            ..method::WRAPPING => {
                let (a, b) = args(self);
                self.plain(BIN[n.op as usize], ty, a, b)
            }
            method::SQRT..method::POWF => {
                let a = self.expr(n.a, To::Value);
                self.emit(Inst::Float { op: FLOATS[(n.op - method::SQRT) as usize], ty, a })
            }
            _ => {
                let f = CFn::ALL[(n.op - method::POWF) as usize];
                let args = if f.sig().0.len() == 2 { let (a, b) = args(self); vec![a, b] } else { vec![self.expr(n.a, To::Value)] };
                self.call_c_float(f, ty, args)
            }
        };
        self.finish(v, to)
    }

    #[cold]
    fn call_c_float(&mut self, f: CFn, ty: Ty, args: Vec<Value>) -> Value {
        let f = if ty == Ty::F32 {
            match f {
                CFn::Pow => CFn::PowF, CFn::Sin => CFn::SinF, CFn::Cos => CFn::CosF, CFn::Tan => CFn::TanF,
                CFn::Atan2 => CFn::Atan2F, CFn::Exp => CFn::ExpF, CFn::Ln => CFn::LnF, CFn::Log2 => CFn::Log2F,
                CFn::Log10 => CFn::Log10F, _ => unreachable!(),
            }
        } else { f };
        self.emit(Inst::CallC { f, args })
    }

    /// The function that a declared type brings along.
    fn helper_of(&mut self, t: Tv, which: Helper) -> SymId {
        let plain = !matches!(which, Helper::Order | Helper::Total | Helper::Shown | Helper::Call | Helper::CallOnce);
        let s = self.tt.as_struct(t).filter(|s| plain && s.args.is_empty() && s.closure.is_none() && !is_std(s.sym)).map(|s| s.sym);
        s.map_or_else(|| self.sigs.make(Made::Helper { of: self.tt.write(t), which }), |s| self.sigs.helper(s, which))
    }
    /// Call a function that no node names.
    fn run(&mut self, callee: SymId, args: Vec<Value>, ret: Ty) -> Value {
        if self.dead { return NO_VALUE }
        self.c.callees.add(callee);
        self.emit(Inst::Call { callee, args: args.into(), ret, caller: Pos::default() })
    }

    /// Call a function with the arguments of `n`, before which comes `this` for a method.
    fn call(&mut self, callee: SymId, this: Option<u32>, n: Node, to: To) -> Value {
        let Some(types) = self.header(callee) else { return NO_VALUE };
        self.call_with(Some(callee), types, this.map(|id| (id, true)), n, to)
    }
    #[cold]
    fn too_many_args(&mut self, n: Node) -> Value {
        self.p.diags.push(crate::diag("unsupported", n.start, n.end, "the arguments and result need too many registers for this call; group some arguments in a struct".into()));
        self.too_many = true;
        NO_VALUE
    }
    /// The same with these types of parameters and result, and the parameters that the result may lead to.
    /// The flag after `this` says whether the function owns that then. Without a callee, `this` is its address, or leads to a `dyn`.
    fn call_with(&mut self, callee: Option<SymId>, (types, ret, kept): ([Tv; 8], Tv, u8), this: Option<(u32, bool)>, n: Node, to: To) -> Value {
        let never = ret == NEVER;
        let (ret, to) = if never { (UNIT, To::Nowhere) } else { (ret, to) };
        let first = this.is_some() as usize;
        let count = n.c as usize + first;
        if count > types.len() { return self.too_many_args(n) }
        let boxed = callee.is_none() && self.tt.boxed(types[0]).is_some();
        let table = boxed || callee.is_none() && self.is_reference(types[0]);
        let whole = if callee.is_some() { by_address(&self.tt, &self.c.vars, &types[..count], ret) } else {
            let mut types = types;
            types[0] = UNIT;
            fits_in(&self.tt, &self.c.vars, &types[..count], ret, ROOM - 1 - table as u64)
        };
        let Some(whole) = whole else { return self.too_many_args(n) };
        // Flags of all the arguments after each one.
        let mut later = [0u8; 8];
        for i in (1..count).rev() { later[i - 1] = later[i] | self.flags(self.p.extra[n.b as usize + i - first]) }
        let mut args = [Arg::None; 8];
        for i in 0..count {
            let id = match this { Some((id, _)) if i == 0 => id, _ => self.p.extra[n.b as usize + i - first] };
            args[i] = match types[i] {
                t if i == 0 && t < DEF && this.is_some_and(|t| !t.1) => {
                    let at = self.place(id, false);
                    let at = self.stable(at, later[i]);
                    if whole & 1 != 0 { Arg::Address(self.in_memory(at, t)) } else { Arg::Scalars(Gift { at, t, forget: false, flight: false, moved_id: NONE }) }
                }
                UNIT => { self.expr(id, To::Nowhere); Arg::None }
                t if is_single(t) => Arg::Scalar(self.hold(id, later[i])),
                t => self.argument(id, t, later[i], whole >> i & 1 != 0, kept >> i & 1 != 0),
            };
        }
        // A method has there how many types stand after its name; what stands before the name of a function ends later.
        let at = if n.kind == K::Method || n.kind == K::Call && n.b as usize >= NAME && self.p.extra[n.b as usize - NAME + 1] < 8 {
            self.name_site(n)
        } else { self.p.place(n.start, n.end) };
        let v = self.finish_call(callee, types[0], ret, boxed, table, &args[..count], at, to);
        if never { self.end(Term::Unreachable) }
        v
    }
    #[inline(never)]
    fn finish_call(&mut self, callee: Option<SymId>, first_ty: Tv, ret: Tv, boxed: bool, table: bool, args: &[Arg], at: u32, to: To) -> Value {
        let several = !is_single(ret) && self.layout(ret).scalars > 1;
        let mut list = Vec::with_capacity(args.len() + several as usize);
        let mut result = Place::Zero;
        if several {
            result = self.target(to, ret);
            if let Place::Locals(_) = result { result = self.new_slot(ret) }
            list.push(self.address(result));
        }
        for &a in args {
            match a {
                Arg::None => {}
                Arg::Scalar(h) => list.push(self.take(h)),
                Arg::Scalars(g) => for (i, (ty, off)) in self.scalars(g.t).into_iter().enumerate() {
                    list.push(self.load(Self::part(g.at, off, i as u32), ty));
                },
                Arg::Whole(Gift { at: p, .. }) | Arg::Address(p) | Arg::Lent(p, ..) => list.push(self.address(p)),
                Arg::Slice(v) => list.extend(self.both(v)),
            }
        }
        if let Some(callee) = callee { self.guard_std_int_call(callee, first_ty, several, &mut list, at); }
        let ty = if is_single(ret) { machine(ret) } else if several || self.layout(ret).scalars == 0 { Ty::Unit } else { self.one_scalar(ret) };
        let data = list.get(several as usize).copied();
        if callee.is_none() {
            let at = list.remove(several as usize + table as usize);
            list.push(if table { self.emit(Inst::Load { ty: Ty::Usize, addr: at, off: 8 }) } else { at });
        }
        let caller = if !self.sigs.check_only && callee.is_some_and(|s| self.tracks_call(s)) { self.pos(at) } else { Pos::default() };
        let before = if self.cleanup { Some(self.before_call(args, data.filter(|_| boxed))) } else { None };
        let v = self.emit(match callee { Some(callee) => Inst::Call { callee, args: list.into(), ret: ty, caller }, None => Inst::CallAt { args: list.into(), ret: ty } });
        if let Some(base) = before { self.drops.truncate(base) }
        // What it held was used up.
        if boxed && let Some(at) = data { self.emit(Inst::CallC { f: CFn::Free, args: vec![at] }); }
        for &a in args {
            match a {
                Arg::Scalars(g) | Arg::Whole(g) if before.is_none() => self.taken(g),
                Arg::Lent(slot, home, t) => self.copy(slot, home, t),
                _ => {}
            }
        }
        if is_single(ret) { return self.finish(if ty == Ty::Unit { NO_VALUE } else { v }, to) }
        if matches!(to, To::Nowhere) {
            if self.tt.owns(&self.c.vars, ret) {
                let p = if several || ty == Ty::Unit { result } else { let p = self.new_place(ret, false); self.store(p, ty, v); p };
                self.own_temporary(p, ret, false);
            }
            return NO_VALUE;
        }
        let p = self.target(to, ret);
        if several { self.copy(result, p, ret) } else { self.store(p, ty, v) }
        self.landed(p, ret, to);
        NO_VALUE
    }

    /// What a panic in a call has to do. Gives how much there was in `drops` before.
    #[cold]
    #[inline(never)]
    fn before_call(&mut self, args: &[Arg], boxed: Option<Value>) -> usize {
        for &a in args {
            if let Arg::Scalars(g) | Arg::Whole(g) = a { self.taken(g) }
        }
        // On a panic, a temporary used as a mutable reference contains
        // the current owner. Write it back before destroying the original.
        let base = self.drops.len();
        if self.cleaning { return base }
        for &a in args {
            if let Arg::Lent(slot, home, t) = a { self.own_what(What::CopyBack(slot, home, t)) }
        }
        if let Some(at) = boxed {
            let l = self.new_local(Ty::Usize);
            self.emit(Inst::Set(l, at));
            self.own_what(What::Allocation(l));
        }
        base
    }
    pub(super) fn tracks_call(&self, callee: SymId) -> bool {
        tracks_sym(self.sigs, callee)
            || self.c.inner.iter().any(|i| i.named && self.tt.as_struct(i.ty).is_some_and(|s| s.sym == callee))
    }

    /// The types of the parameters and the result of a function that is called, which the checker has
    /// seen, and the parameters that the result may lead to.
    fn header(&mut self, callee: SymId) -> Option<([Tv; 8], Tv, u8)> {
        let sigs = self.sigs;
        let from = sigs.made_from(callee);
        let (of, args) = match from.as_deref() { Some(Made::Copy { of, args }) => (*of, &args[..]), Some(_) => return None, None => (callee, &[][..]) };
        let Some(Sig::Fn(f)) = sigs.signature(of) else { return None };
        let named = |tt: &mut Types, t: &Type| if let Type::Prim(p) = t { *p as Tv } else {
            let t = tt.resolve(t, "", At::Fn).unwrap_or(ERR);
            if t != ERR && !tt.is_open(t) { return t }
            // It may follow from what is still to be shown.
            while let Some(w) = tt.wants.pop() { tt.satisfy(&w, 0); }
            if t == ERR || tt.is_open(t) { tt.blocked = true; if !tt.is_over() { tt.sigs.lose(format!("a type in the header of `{}` is not known", tt.sigs.name(of))) } }
            t
        };
        let all = |tt: &mut Types| {
            let mut types = [UNIT; 8];
            for (t, p) in types.iter_mut().zip(&f.params) { *t = named(tt, p) }
            let ret = named(tt, &f.ret);
            let ret = tt.vars.settle(ret);
            for t in &mut types { *t = tt.closed(*t) }
            (types, tt.closed(ret))
        };
        if from.is_none() {
            // Names mean something else in the library.
            let (types, ret) = if self.tt.frame.std == is_std(callee) { all(&mut self.tt) } else { self.tt.inside(callee, vec![], all) };
            return Some((types, ret, self.tt.kept_by(f)));
        }
        let env = args.iter().map(|t| self.tt.known(t)).collect();
        let (types, ret) = self.tt.inside(of, env, all);
        let kept = if types.iter().chain([&ret]).any(|t| self.tt.holds(&self.c.vars, *t)) { u8::MAX } else { 0 };
        Some((types, ret, kept))
    }

    /// Evaluate an argument for a parameter that is not a scalar. `whole`: it is passed by address.
    /// `kept`: the result may lead to what it refers to.
    fn argument(&mut self, id: u32, t: Tv, later: u8, whole: bool, kept: bool) -> Arg {
        if whole && self.is_reference(t) {
            let pair = self.new_slot(t);
            let v = self.view(id);
            let [at, len] = self.both(v);
            self.set_word(pair, 0, at);
            self.set_word(pair, 1, len);
            return Arg::Address(pair);
        }
        if t == REF_STR { let v = self.view(id); return Arg::Slice(self.steady(v, later)) }
        let Some(d) = self.tt.get(t).filter(|_| self.tt.is_ref(t)) else {
            return match self.layout(t).scalars {
                0 => { self.expr(id, To::Nowhere); Arg::None }
                _ if whole => Arg::Whole(self.given(id, t, later, true)),
                _ => Arg::Scalars(self.given(id, t, later, false)),
            };
        };
        if self.is_wide(t) { let v = self.view(id); return Arg::Slice(self.steady(v, later)) }
        let elem = self.c.vars.settle(d.elem);
        if d.kind == Kind::Ref { self.borrowed = whole_of(&self.p, id) }
        let p = self.place(id, kept || elem < STRUCT || !matches!(self.tt.kind(elem), Some(Kind::Vec | Kind::String | Kind::RefStr)));
        let p = self.stable(p, later);
        match (self.in_memory(p, elem), d.kind) {
            (slot, Kind::RefMut) if slot != p => Arg::Lent(slot, p, elem),
            (slot, _) => Arg::Address(slot),
        }
    }

    fn block(&mut self, b: Node, to: To) -> Value {
        let (base, floor) = self.scope();
        for i in b.a..b.a + b.b {
            let s = self.p.extra[i as usize];
            let n = self.p.nodes[s as usize];
            let temps = self.scope().0;
            if n.kind == K::Bind {
                self.unpack(n, temps);
                let from = self.p.nodes[n.b as usize];
                if n.flags & APART != 0 && from.kind == K::Path { self.own_after(self.homes[from.c as usize], temps) }
                continue;
            }
            if self.is_place(s) && self.tt.owns(&self.c.vars, self.c.ty(s)) {
                // `x;` lets it go here.
                let (t, p) = (self.c.ty(s), self.new_place(self.c.ty(s), false));
                self.expr_into(s, p, t);
                self.own(p, t);
                self.unwind(temps);
                continue;
            }
            if n.kind != K::Let {
                self.expr(s, To::Nowhere);
                self.unwind(temps);
                if n.kind == K::Raw {
                    for o in &mut self.drops[temps..] { o.lasts = false }
                }
                continue;
            }
            if n.flags & WILD != 0 {
                self.wild_let(n, temps);
                continue;
            }
            let t = self.c.vars.settle(self.c.decls[n.c as usize].ty);
            let home = self.variable(n.c);
            if n.b != NONE { self.expr_into(n.b, self.own_place(home, t), t) } else if t >= STRUCT { self.forget(home, t) }
            let from = self.drops.len();
            if t >= STRUCT { self.own_decl(n.c, home, t) }
            if n.b == NONE && !self.dead && self.tt.is_silent(&self.c.vars, t) { self.gone(home, t) }
            if from > temps { let own = self.drops.split_off(from); self.declared(temps, own) }
        }
        self.scope();
        let v = if b.c != NONE { self.whole(b.c, to) } else { self.finish(NO_VALUE, unit(to)) };
        self.floor = floor;
        self.close(base, v, b.c, to)
    }
    /// End a scope, and keep the value `v` of `id` if `to` says that it is wanted here.
    fn close(&mut self, base: usize, v: Value, id: u32, to: To) -> Value {
        if self.drops.len() == base { return v }
        let kept = if matches!(to, To::Value) && v != NO_VALUE { self.keep(v, id, CF) } else { Held::Now(v) };
        self.unwind(base);
        self.take(kept)
    }

    fn leaf(&self, id: u32) -> bool {
        matches!(self.p.nodes[id as usize].kind, K::Path | K::Lit | K::Bool | K::Char | K::Float | K::Const | K::Number)
    }

    /// Can `id` be evaluated for free, with no side effect or panic?
    fn cheap(&self, id: u32) -> bool {
        let leaf = |id: u32| self.leaf(id);
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Bin => n.op >= CMP && !is_128_ty(self.ty(n.a)) && leaf(n.a) && leaf(n.b),
            K::Not => leaf(n.a),
            _ => leaf(id),
        }
    }

    /// `&&` or `||` as a value.
    fn logic(&mut self, id: u32, n: Node, to: To) -> Value {
        let and = n.kind == K::And;
        if self.cheap(n.b) {
            // No need to branch around the right side.
            let a = self.expr(n.a, To::Value);
            let b = self.expr(n.b, To::Value);
            let op = if and { BinOp::And } else { BinOp::Or };
            let v = self.emit(Inst::Bin { op, ty: Ty::Bool, a, b, trap: false, pos: Pos::default() });
            return self.finish(v, to);
        }
        let used = self.spread(id, to);
        let (more, short, join) = (self.label(), self.label(), self.label());
        let (base, floor) = self.scope();
        if and { self.condition(n.a, more, short, base) } else { self.condition(n.a, short, more, base) }
        self.place_label(more);
        self.expr(n.b, used);
        self.unwind(base);
        self.floor = floor;
        self.jump(join);
        self.place_label(short);
        if !matches!(used, To::Nowhere) {
            let v = self.constant(Ty::Bool, !and as u64);
            self.finish(v, used);
        }
        self.jump(join);
        self.place_label(join);
        self.gather(to, used)
    }

    /// Branch on a condition. What is in `drops` from `base` on is only there if the conditions
    /// before it hold, so it is freed on the way to `no`.
    fn condition(&mut self, id: u32, yes: Label, no: Label, base: usize) {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Bin if self.tt.frame.std && let Some(x) = self.settled(id) => if x { self.jump(yes) } else { self.leave(base, no) },
            K::And => {
                let more = self.label();
                self.condition(n.a, more, no, base);
                self.place_label(more);
                self.condition(n.b, yes, no, base);
            }
            // Nothing in these is there afterwards.
            K::Or | K::Not if self.drops.len() > base => {
                let out = self.label();
                self.condition(id, yes, out, self.drops.len());
                self.on_the_way(out, base, no);
            }
            K::Or => {
                let more = self.label();
                self.condition(n.a, yes, more, base);
                self.place_label(more);
                self.condition(n.b, yes, no, base);
            }
            K::Not => self.condition(n.a, no, yes, base),
            K::Bool if n.op == 0 => if n.a != 0 { self.jump(yes) } else { self.leave(base, no) },
            K::Is => self.fits(n, yes, no, base),
            K::Raw if (special::LOUD..=special::IN_PLACE).contains(&n.op) => if self.known_now(n) { self.jump(yes) } else { self.leave(base, no) },
            K::Match => self.choose_between(n, Goal::Fork(yes, no, base)),
            _ => {
                let (temps, floor) = self.scope();
                let cond = if matches!(n.kind, K::Bin | K::Path | K::Bool) { self.expr(id, To::Value) } else { self.whole_in(id, To::Value) };
                let cond = self.close(temps, cond, id, To::Value);
                self.floor = floor;
                let no = self.way_out(base, no);
                self.end(Term::Branch { cond, then: yes, els: no });
            }
        }
    }
    /// The answer to a question of the library that is known while code is made.
    fn settled(&self, id: u32) -> Option<bool> {
        let n = self.p.nodes[id as usize];
        match n.kind {
            K::Raw if (special::LOUD..=special::IN_PLACE).contains(&n.op) => Some(self.known_now(n)),
            K::And => if self.settled(n.a)? { self.settled(n.b) } else { Some(false) },
            K::Or => if self.settled(n.a)? { Some(true) } else { self.settled(n.b) },
            K::Not => self.settled(n.a).map(|x| !x),
            K::Bin if n.op >= CMP => {
                let (a, b) = (self.settled_number(n.a)?, self.settled_number(n.b)?);
                match n.op - CMP { 0 => Some(a == b), 1 => Some(a != b), _ => None }
            }
            _ => None,
        }
    }
    /// The same for a number: `kind_of`, or some bits of it.
    fn settled_number(&self, id: u32) -> Option<u64> {
        let n = self.p.nodes[id as usize];
        match n.kind {
            // What `fused` tells is asked for when the number is made.
            K::Raw if n.op == special::KIND_OF => { let t = self.c.vars.settle(self.c.ty(n.a)); self.tt.fuse_of(t).is_none().then(|| self.tt.kind_of(&self.c.vars, t)) }
            K::Lit => Some(n.a as u64 | (n.b as u64) << 32),
            K::Bin if n.op == BinOp::And as u8 => { let b = self.settled_number(n.b)?; Some(self.settled_number(n.a)? & b) }
            _ => None,
        }
    }
    /// Free on the way from `label`, which begins here, to `to`.
    fn on_the_way(&mut self, label: Label, base: usize, to: Label) {
        self.place_label(label);
        self.leave(base, to);
    }

    fn if_expr(&mut self, id: u32, to: To) -> Value {
        let used = self.spread(id, to);
        let join = self.label();
        let mut n = self.p.nodes[id as usize];
        let (base, floor) = self.scope();
        loop {
            // Only the side that runs becomes code, and only what that calls is needed.
            if self.tt.frame.std && let Some(first) = self.settled(n.a) {
                self.skipped = true;
                if first { self.expr(n.b, if n.c == NONE { unit(used) } else { used }); break }
                if n.c == NONE { self.finish(NO_VALUE, unit(used)); break }
                let e = self.p.nodes[n.c as usize];
                if e.kind != K::If { self.expr(n.c, used); break }
                n = e;
                continue
            }
            let (yes, no) = (self.label(), self.label());
            self.condition(n.a, yes, no, base);
            self.place_label(yes);
            // Without an `else`, the value is `()`.
            self.expr(n.b, if n.c == NONE { unit(used) } else { used });
            self.unwind(base);
            self.jump(join);
            self.place_label(no);
            if n.c == NONE {
                self.finish(NO_VALUE, unit(used));
                break;
            }
            let e = self.p.nodes[n.c as usize];
            if e.kind != K::If {
                self.expr(n.c, used);
                break;
            }
            n = e;
        }
        self.floor = floor;
        self.jump(join);
        self.place_label(join);
        self.gather(to, used)
    }

    fn while_loop(&mut self, n: Node) {
        if self.cuts.is_some() { self.loop_header_cuts(n.b, Some(n.a)) }
        let (head, body, exit) = (self.label(), self.label(), self.label());
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let (base, floor) = self.scope();
        self.loops.push(LoopTo { exit, next: head, to: To::Nowhere, base });
        self.condition(n.a, body, exit, base);
        self.place_label(body);
        self.expr(n.b, To::Nowhere);
        self.loops.pop();
        self.unwind(base);
        self.floor = floor;
        if self.cuts.is_some() && !self.dead { self.carry(exit) }
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
    }

    fn for_loop(&mut self, n: Node) {
        let (base, floor) = self.scope();
        let decl = (n.flags & WILD == 0).then(|| self.p.extra[n.a as usize + 2]);
        if n.op == range::OTHER { self.for_head(n, decl) } else { self.for_range(n, decl) }
        // What the head has made stays until here.
        self.unwind(base);
        self.floor = floor;
    }

    fn for_range(&mut self, n: Node, decl: Option<u32>) {
        if is_128_ty(self.ty(n.b)) { return self.for_range128(n, decl) }
        let to = self.p.extra[n.a as usize + 3];
        let ty = self.scalar(n.b);
        let first = self.hold(n.b, self.flags(to));
        // The end is evaluated once.
        let end = if matches!(self.p.nodes[to as usize].kind, K::Lit | K::Const | K::Number) { Held::Later(to) } else {
            let v = self.expr(to, To::Value);
            self.keep_as(v, ty)
        };
        // The variable itself counts, unless the body could change it.
        let mut var = Place::Zero;
        let mut own = false;
        if let Some(d) = decl {
            let info = self.c.decls[d as usize];
            var = self.new_place(self.c.vars.settle(info.ty), info.mem);
            self.homes[d as usize] = var;
            own = !info.mutable && !info.mem;
        }
        let count = match var { Place::Locals(l) if own => Local(l), _ => self.new_local(ty) };
        let v = self.take(first);
        self.emit(Inst::Set(count, v));
        let (head, body, next, exit) = (self.label(), self.label(), self.label(), self.label());
        let closed = n.op == range::CLOSED;
        let test = |l: &mut Self, op, then, els| {
            let a = l.emit(Inst::Get(count));
            let b = l.take(end);
            let cond = l.emit(Inst::Cmp { op, ty, a, b });
            l.end(Term::Branch { cond, then, els });
        };
        // `a..=b` may end at the largest number, so there the test for the end
        // comes before the step.
        if self.cuts.is_some() { self.loop_header_cuts(n.c, None) }
        if closed { test(self, CmpOp::Le, body, exit) } else { self.jump(head) }
        self.depth += 1;
        if !closed {
            self.place_label(head);
            test(self, CmpOp::Lt, body, exit);
        }
        self.place_label(body);
        if !own && var != Place::Zero {
            let v = self.emit(Inst::Get(count));
            self.store(var, ty, v);
        }
        self.turn(n.c, next, exit);
        if closed {
            let step = self.label();
            test(self, CmpOp::Eq, exit, step);
            self.place_label(step);
        }
        let (a, b) = (self.emit(Inst::Get(count)), self.constant(ty, 1));
        let mut v = self.plain(BinOp::Add, ty, a, b);
        let last = self.p.nodes[to as usize];
        if self.ty(n.b) == CHAR && !(last.kind == K::Char && last.a <= 0xD800) {
            // There are no characters from U+D800 to U+DFFF.
            let gap = self.constant(ty, 0xD800);
            let gap = self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a: v, b: gap });
            let gap = self.emit(Inst::Cast { from: Ty::Bool, to: ty, a: gap });
            let size = self.constant(ty, 0x800);
            let skip = self.plain(BinOp::Mul, ty, gap, size);
            v = self.plain(BinOp::Add, ty, v, skip);
        }
        self.emit(Inst::Set(count, v));
        self.jump(if closed { body } else { head });
        self.depth -= 1;
        self.place_label(exit);
    }

    /// The body of a loop, up to its end at `next`.
    fn turn(&mut self, body: u32, next: Label, exit: Label) {
        self.loops.push(LoopTo { exit, next, to: To::Nowhere, base: self.drops.len() });
        self.expr(body, To::Nowhere);
        self.loops.pop();
        self.jump(next);
        self.place_label(next);
        if self.cuts.is_some() && !self.dead { self.carry(exit) }
    }

    fn loop_expr(&mut self, id: u32, n: Node, to: To) -> Value {
        let used = self.spread(id, to);
        let (head, exit) = (self.label(), self.label());
        // A block has only one turn.
        let again = n.op != BLOCK;
        if again {
            if self.cuts.is_some() { self.loop_header_cuts(n.a, None) }
            self.jump(head);
            self.depth += 1;
            self.place_label(head);
        }
        self.loops.push(LoopTo { exit, next: head, to: used, base: self.drops.len() });
        self.expr(n.a, To::Nowhere);
        self.loops.pop();
        if again {
            self.jump(head);
            self.depth -= 1;
        }
        self.place_label(exit);
        self.gather(to, used)
    }
}

/// The value of an index that is a number or a constant.
fn known_index(n: Node) -> Option<u64> { matches!(n.kind, K::Lit | K::Const | K::Number).then_some(n.a as u64 | (n.b as u64) << 32) }

/// Where to put `()`: like `to`, but it is never stored.
fn unit(to: To) -> To { if matches!(to, To::Return) { To::Return } else { To::Nowhere } }

fn tracks_sym(sigs: &Sigs, callee: SymId) -> bool {
    let sym = match sigs.made_from(callee).as_deref() {
        Some(Made::Copy { of, .. }) => *of,
        _ => callee,
    };
    if is_std(sym) { return tracks(sigs.name(sym)) }
    if let Some(Sig::Fn(f)) = sigs.signature(sym) && (f.tracked || !f.has_self) { return f.tracked }
    // User implementations of `std::ops::Index` and `IndexMut` inherit `#[track_caller]`.
    let name = sigs.name(sym);
    let Some((owner, method)) = name.rsplit_once("::") else { return false };
    let want = match method { "index" => "Index", "index_mut" => "IndexMut", _ => return false };
    let Some((_, Sig::Impl(imp))) = sigs.look(owner, false) else { return false };
    let Some((std_trait, _)) = crate::instance::std_item(want) else { return false };
    sigs.look(&imp.of.name, false).is_some_and(|(t, _)| t == std_trait)
}

// These operations report a panic at the call site in Rust 1.100.
// Include the private helpers that implement their range checks. Methods
// with the same name on other types need not have the same contract.
fn tracks(name: &str) -> bool {
    match name {
        "panic_any" | "scope" | "bounds_ends" | "RefCell::borrow" | "RefCell::borrow_mut" |
        "RefCell::replace" | "RefCell::replace_with" |
        "i8::clamp" | "i16::clamp" | "i32::clamp" | "i64::clamp" | "i128::clamp" | "isize::clamp" |
        "u8::clamp" | "u16::clamp" | "u32::clamp" | "u64::clamp" | "u128::clamp" | "usize::clamp" | "char::clamp" |
        "[]::windows" | "[]::chunks" | "[]::chunks_mut" | "[]::chunks_exact" | "[]::chunks_exact_mut" |
        "[]::rchunks" | "[]::rchunks_mut" | "[]::as_chunks" | "[]::as_chunks_mut" | "[]::as_rchunks" | "[]::as_rchunks_mut" | "[]::array_windows" | "[]::rchunks_exact" | "[]::rchunks_exact_mut" |
        "[]::split_at" | "[]::split_at_mut" | "[]::copy_within" | "[]::swap" | "[]::swap_with_slice" | "[]::clone_from_slice" |
        "Vec::split_off" | "Vec::insert" | "Vec::insert_mut" | "Vec::remove" | "String::insert" |
        "String::remove" | "String::truncate" | "String::split_off" | "String::replace_range" |
        "String::drain" | "String::extend_from_within" => true,
        _ => matches!(name.rsplit("::").next(), Some("index" | "index_mut" | "ends" | "cut"))
            || name.starts_with("<RefCell<")
                && (name.ends_with(" as Clone>::clone") || name.ends_with(" as Clone>::clone_from"))
            || name.split_once("::").is_some_and(|(of, name)| (name.starts_with("strict_") || matches!(name, "wrapping_div_euclid" | "wrapping_rem_euclid")) && of.starts_with(['i', 'u']))
            || name.starts_with("<Duration as Div<")
            || name.starts_with("<Duration as DivAssign<")
            || (name.starts_with("<Instant as ") || name.starts_with("<SystemTime as "))
                && (name.ends_with("::add") || name.ends_with("::sub")),
    }
}
