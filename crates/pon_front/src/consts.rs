//! The values of constants and array lengths. Everything in an expression is
//! evaluated, also what would never run, so an error anywhere refuses it.
use crate::builtin as method;
use crate::check::{Checker, scalar};
use crate::parse::*;
use crate::types::*;
use crate::diag;
use crate::instance::{NOBODY, Worth, is_cell};
use crate::modules::NOWHERE;
use crate::run::Stop;
use pon_ir::{BinOp, Diag, SymId, Ty};
use std::cell::Cell;
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

/// The types of an expression.
/// `wraps`: numbers that are too large lose their upper bits, and this says that it happened.
#[derive(Clone, Copy)]
pub struct Typed<'t, 's> { pub tys: &'t [Tv], pub vars: &'t Vars, pub tt: &'t Types<'s>, pub wraps: Option<&'t Cell<bool>> }
impl Typed<'_, '_> {
    /// What is left of a number that is too large, or else what is wrong with it.
    fn cut<T>(&self, left: T, bad: Bad) -> Result<T, Bad> { match self.wraps { Some(w) => { w.set(true); Ok(left) } None => Err(bad) } }
    pub fn ty(&self, node: u32) -> Tv { self.vars.settle(self.tys[node as usize]) }
    /// How many elements the array has.
    fn len(&self, node: u32) -> u64 { self.tt.get(self.ty(node)).map_or(0, |d| d.len) }
}

/// The value of a constant of a type that is not a number or the like.
#[derive(PartialEq, Debug)]
pub enum Tree {
    Bits(u64),
    Bits128(u128),
    Text(String),
    /// What a reference leads to.
    Link(Arc<Tree>),
    Static(SymId, Arc<Tree>),
    /// The fields of a struct, tuple or variant, whose number comes first; otherwise that is NONE.
    Parts(u32, Vec<Arc<Tree>>),
    List(Vec<Arc<Tree>>),
    Repeat(Arc<Tree>, u64),
    /// A list of `u8`.
    Bytes(Vec<u8>),
    /// A pointer to this function.
    Func(SymId),
}
impl Tree {
    /// Look through references.
    pub fn behind(self: &Arc<Tree>) -> &Arc<Tree> { let mut t = self; while let Tree::Link(i) = &**t { t = i } t }
    fn len(&self) -> Option<u64> {
        Some(match self { Tree::Text(s) => s.len() as u64, Tree::List(v) => v.len() as u64, Tree::Repeat(_, n) => *n, Tree::Bytes(b) => b.len() as u64, _ => return None })
    }
}

/// Code, place and message.
type Bad = (&'static str, (u32, u32), String);

/// The value of the constant expression `text`, which must have the type `ty`: its
/// bits, or for text an index into `Types::texts`, or for other types into `Types::trees`. Diagnostics
/// are relative to it. `of` is the constant, or `NOBODY`.
pub fn value(tt: &mut Types, text: &str, ty: Tv, of: (&str, SymId)) -> Result<u64, (Vec<Diag>, Trouble)> { value_in(tt, text, ty, of, false) }
fn value_in(tt: &mut Types, text: &str, ty: Tv, (owner, of): (&str, SymId), length: bool) -> Result<u64, (Vec<Diag>, Trouble)> {
    if of != NOBODY && let Some(w) = tt.sigs.known_worth(of) {
        tt.used_too(&w.uses);
        return Ok(tt.keep_tree(ty, &w.is));
    }
    // The names in the length of an array begin at the root of the file.
    let home = tt.sigs.modules().map_or(0, |m| if length { NOWHERE } else { m.stands(if of == NOBODY { owner } else { tt.sigs.name(of) }) });
    let home = std::mem::replace(&mut tt.home, home);
    let r = if of == NOBODY { value_here(tt, text, ty, (owner, of)) } else {
        // It is kept for all others that need it, with everything that it depends on.
        let ((r, uses), missed) = crate::types::missed_in(|| tt.apart(|tt| value_here(tt, text, ty, (owner, of))));
        tt.used_too(&uses);
        r.map(|is| { if !missed { tt.sigs.keep_worth(of, Worth { is: is.clone(), uses }) } is })
    };
    tt.home = home;
    r.map(|v| tt.keep_tree(ty, &v))
}
fn value_here(tt: &mut Types, text: &str, ty: Tv, (owner, of): (&str, SymId)) -> Result<Arc<Tree>, (Vec<Diag>, Trouble)> {
    let mut p = Parser::new(text, Some(owner).filter(|o| !o.is_empty()));
    p.lx.marked = tt.sigs.marked;
    p.allows = tt.sigs.allows(of);
    p.scope.mods = tt.modules();
    p.lx.made = tt.home == NOWHERE;
    let e = p.only_expr();
    if p.fatal { return Err((p.diags, Trouble::Blocked)) }
    let outer = std::mem::replace(&mut tt.blocked, false);
    let in_vec = std::mem::replace(&mut tt.in_vec, 0);
    let depth = p.nodes[e as usize].depth;
    let (at, was) = (tt.at, tt.is_over());
    let checked = tt.deeper(depth, |tt| {
        let mut c = Checker::new(&mut p, tt, UNIT);
        c.constant(e, ty);
        c.done()
    });
    (tt.in_vec, tt.at) = (in_vec, at);
    tt.moved(was);
    let blocked = std::mem::replace(&mut tt.blocked, outer);
    let checked = checked.map_err(|t| (vec![], t))?;
    if let Some(at) = tt.cycle.take() { return Err((p.diags, Trouble::Cycle(at))) }
    if blocked || !p.diags.is_empty() { return Err((p.diags, Trouble::Blocked)) }
    // The length of an array may be a variable of this constant, and `Types` asks its own variables for that.
    let outer = std::mem::replace(&mut tt.vars, checked.vars);
    let found = found(tt, &p, &checked.tys, (e, ty), of);
    tt.vars = outer;
    // It takes more than looking at it.
    found.unwrap_or_else(|| ran(tt, text, ty, (owner, of)))
}
/// The value of what was checked, or nothing if it has to run. Apart, because checking one constant leads to others.
#[cfg_attr(debug_assertions, inline(never))]
fn found(tt: &Types, p: &Parser, tys: &[Tv], (e, ty): (u32, Tv), of: SymId) -> Option<Result<Arc<Tree>, (Vec<Diag>, Trouble)>> {
    let typed = Typed { tys, vars: &tt.vars, tt, wraps: None };
    if of != NOBODY && (tt.holds_cell(&tt.vars, ty) || tt.owns(&tt.vars, ty)) {
        let (shows, missed) = crate::types::missed_in(|| shows_cell(p, typed, e));
        if !missed { tt.sigs.keep_cell(of, shows) }
    }
    match eval_or_tree(p, typed, e, ty) {
        Err(("unsupported", ..)) if !p.nodes.iter().any(|n| n.kind == K::Number) => None,
        r => Some(r.map_err(|(code, at, msg)| (vec![diag(code, at.0, at.1, msg)], Trouble::Blocked))),
    }
}
/// The same by running it like a function.
#[inline(never)]
pub fn ran(tt: &mut Types, text: &str, ty: Tv, (owner, of): (&str, SymId)) -> Result<Arc<Tree>, (Vec<Diag>, Trouble)> {
    let mut diags = vec![];
    let v = tt.sigs.worth(of, |m| {
        let low = crate::of_value(text, ty, (owner, of), tt).map_err(|d| { diags = d; Stop::Blocked })?;
        m.uses.extend(low.uses);
        m.uses.extend(low.callees.iter().filter(|c| !crate::instance::is_made(**c)));
        m.value(Rc::new(low.ir), tt, ty)
    });
    let v = v.map_err(|s| match s.trouble() {
        Trouble::Report(code, m, _) => (vec![diag(code, 0, text.len() as u32, m)], Trouble::Blocked),
        t => (diags, t),
    })?;
    tt.used_too(&v.uses);
    Ok(v.is.clone())
}

/// The length in an array type, or another number of type `ty` in a type. Its place is lost, so an error is
/// reported for the type.
pub fn length(tt: &mut Types, text: &str, ty: Tv, owner: &str) -> Result<u64, Trouble> {
    value_in(tt, text, ty, (owner, NOBODY), true).map_err(|(diags, t)| match diags.into_iter().next() {
        Some(d) => Trouble::Report(d.code, format!("in the length: {}", d.message), None),
        // Each declaration may be shallow enough, and only this use of the last one too deep.
        None if tt.starts_too_deep() => Trouble::Report(tt.deep_code(), tt.why_deep().into(), None),
        None => t,
    })
}

/// A constant of a primitive type, such as `i32::MAX` or `u128::MAX`.
pub fn builtin128(t: Tv, name: &[u8]) -> Option<u128> {
    if t == I128 { return match name { b"MAX" => Some(i128::MAX as u128), b"MIN" => Some(i128::MIN as u128), _ => None } }
    if t == U128 { return match name { b"MAX" => Some(u128::MAX), b"MIN" => Some(0), _ => None } }
    builtin(t, name).map(|v| v as u128)
}

/// A constant of a single-scalar primitive type, such as `i32::MAX`.
pub fn builtin(t: Tv, name: &[u8]) -> Option<u64> {
    if matches!(t, F64 | F32) && let Some(v) = float_number(t, name) { return Some(v as i32 as i64 as u64) }
    if t == F64 {
        let v = match name {
            b"MAX" => f64::MAX, b"MIN" => f64::MIN, b"INFINITY" => f64::INFINITY, b"NEG_INFINITY" => f64::NEG_INFINITY,
            b"NAN" => f64::NAN, b"EPSILON" => f64::EPSILON, b"MIN_POSITIVE" => f64::MIN_POSITIVE, _ => return None,
        };
        return Some(v.to_bits());
    }
    if t == F32 {
        let v = match name {
            b"MAX" => f32::MAX, b"MIN" => f32::MIN, b"INFINITY" => f32::INFINITY, b"NEG_INFINITY" => f32::NEG_INFINITY,
            b"NAN" => f32::NAN, b"EPSILON" => f32::EPSILON, b"MIN_POSITIVE" => f32::MIN_POSITIVE, _ => return None,
        };
        return Some(v.to_bits() as u64);
    }
    if t == CHAR { return match name { b"MAX" => Some(char::MAX as u64), b"MIN" => Some(0), b"REPLACEMENT_CHARACTER" => Some(char::REPLACEMENT_CHARACTER as u64), _ => None } }
    if !is_int_ty(t) || is_128_ty(t) { return None }
    let (max, signed) = limit(t);
    match name { b"MAX" => Some(max), b"MIN" => Some(if signed { max + 1 } else { 0 }), _ => None }
}

/// A constant of `f64` or `f32` that is a whole number, and its type: `u32` or `i32`.
pub fn float_number_type(name: &[u8]) -> Option<Tv> {
    match name { b"RADIX" | b"MANTISSA_DIGITS" | b"DIGITS" => Some(U32), b"MIN_EXP" | b"MAX_EXP" | b"MIN_10_EXP" | b"MAX_10_EXP" => Some(I32), _ => None }
}
fn float_number(t: Tv, name: &[u8]) -> Option<i32> {
    let of = |wide: i32, small: i32| Some(if t == F64 { wide } else { small });
    match name {
        b"RADIX" => Some(2), b"MANTISSA_DIGITS" => of(53, 24), b"DIGITS" => of(15, 6), b"MIN_EXP" => of(-1021, -125), b"MAX_EXP" => of(1024, 128),
        b"MIN_10_EXP" => of(-307, -37), b"MAX_10_EXP" => of(308, 38), _ => None,
    }
}

/// What `std::f64::consts` has.
pub fn of_f64(name: &[u8]) -> Option<f64> {
    use std::f64::consts::*;
    Some(match name {
        b"PI" => PI, b"TAU" => TAU, b"E" => E, b"SQRT_2" => SQRT_2, b"LN_2" => LN_2, b"LN_10" => LN_10, b"LOG2_E" => LOG2_E, b"LOG2_10" => LOG2_10, b"LOG10_E" => LOG10_E, b"LOG10_2" => LOG10_2,
        b"FRAC_PI_2" => FRAC_PI_2, b"FRAC_PI_3" => FRAC_PI_3, b"FRAC_PI_4" => FRAC_PI_4, b"FRAC_PI_6" => FRAC_PI_6, b"FRAC_PI_8" => FRAC_PI_8,
        b"FRAC_1_PI" => FRAC_1_PI, b"FRAC_2_PI" => FRAC_2_PI, b"FRAC_1_SQRT_2" => FRAC_1_SQRT_2, b"FRAC_2_SQRT_PI" => FRAC_2_SQRT_PI, b"GOLDEN_RATIO" => 1.618033988749894848204586834365638118, b"EULER_GAMMA" => 0.577215664901532860606512090082402431,
        _ => return None,
    })
}

/// What `std::f32::consts` has.
pub fn of_f32(name: &[u8]) -> Option<f32> {
    use std::f32::consts::*;
    Some(match name {
        b"PI" => PI, b"TAU" => TAU, b"E" => E, b"SQRT_2" => SQRT_2, b"LN_2" => LN_2, b"LN_10" => LN_10, b"LOG2_E" => LOG2_E, b"LOG2_10" => LOG2_10, b"LOG10_E" => LOG10_E, b"LOG10_2" => LOG10_2,
        b"FRAC_PI_2" => FRAC_PI_2, b"FRAC_PI_3" => FRAC_PI_3, b"FRAC_PI_4" => FRAC_PI_4, b"FRAC_PI_6" => FRAC_PI_6, b"FRAC_PI_8" => FRAC_PI_8,
        b"FRAC_1_PI" => FRAC_1_PI, b"FRAC_2_PI" => FRAC_2_PI, b"FRAC_1_SQRT_2" => FRAC_1_SQRT_2, b"FRAC_2_SQRT_PI" => FRAC_2_SQRT_PI, b"GOLDEN_RATIO" => 1.618033988749894848204586834365638118, b"EULER_GAMMA" => 0.577215664901532860606512090082402431,
        _ => return None,
    })
}

/// The bits of `v` as a number of type `ty`.
pub fn wide(ty: Ty, v: u64) -> i128 {
    let up = 64 - ty.bits();
    if ty.is_signed() { ((v << up) as i64 >> up) as i128 } else { v as i128 }
}

/// The code and message for a constant with this value that needs itself. rustc allows that inside of a closure, because what one does is no part
/// of the value.
#[cold]
pub fn needs_own_value(value: &str) -> (&'static str, &'static str) {
    let is_closure = |i: usize| {
        let before = value[..i].trim_end();
        before.ends_with(['=', '(', ',', '{', '[', ';', '>', '&', '!']) || before.is_empty() || ["move", "return", "else"].iter().any(|w| before.ends_with(w))
    };
    if value.match_indices('|').any(|(i, _)| is_closure(i)) {
        ("unsupported", "a closure in the value of a constant cannot use the constant itself; write a function, and use its name as the value")
    } else { ("recursive-constant", "the value of this constant depends on itself") }
}

/// Is this made here, only to take a part of it, and must the rest be freed? Whether that can be is not seen here.
fn is_lost(p: &Parser, c: Typed, mut id: u32) -> bool {
    while p.nodes[id as usize].kind == K::Ref { id = p.nodes[id as usize].a }
    let n = p.nodes[id as usize];
    let t = c.ty(id);
    if t < STRUCT || !c.tt.owns(c.vars, t) { return false }
    match n.kind {
        // The value of another constant is made here once more, unless nothing in it has to go away.
        K::Table if n.op == 0 && n.c != NONE => c.tt.sigs.shows_cell(SymId(n.c)),
        K::Table | K::Nothing | K::Deref | K::Path => false,
        K::Field | K::Index => is_lost(p, c, whole_of(p, id)),
        _ => true,
    }
}
#[inline(never)]
fn eval_or_tree(p: &Parser, c: Typed, e: u32, ty: Tv) -> Result<Arc<Tree>, Bad> {
    if let Some(&n) = p.nodes.iter().find(|n| n.kind == K::Ref && n.op & FOREVER == 0 && is_lost(p, c, whole_of(p, n.a))) {
        return Err(unfit(n));
    }
    if is_single(ty) { eval(p, c, e).map(|b| Tree::Bits(b).into()) } else { tree(p, c, e) }
}
/// Evaluate a checked expression of any type.
fn tree(p: &Parser, c: Typed, id: u32) -> Result<Arc<Tree>, Bad> {
    let n = p.nodes[id as usize];
    let part = match n.kind { K::Field | K::Index => n.a, K::Struct => p.rest_of(n, 0).map_or(NONE, |r| r.0), _ => NONE };
    if part != NONE && is_lost(p, c, part) { return Err(unfit(n)) }
    // Values may be nested deep, so each kind has a frame of its own instead of a part in this one.
    match n.kind {
        K::Tuple => parts(p, c, n, NONE),
        K::Variant => parts(p, c, n, n.c),
        K::Array if n.op != VEC => Ok(Tree::List(trees(p, c, n)?).into()),
        K::Struct => of_struct(p, c, n),
        K::Field => field(p, c, n),
        K::Index => element(p, c, n),
        K::If if n.c != NONE => chosen(p, c, n),
        K::Block if n.b == 0 && n.c != NONE => tree(p, c, n.c),
        K::Ref if n.op & PASS_MUT == 0 && !c.tt.holds_cell(c.vars, c.ty(n.a)) => Ok(Tree::Link(if n.op & FOREVER != 0 { held(p, c, n.a)? } else { tree(p, c, n.a)? }).into()),
        K::Repeat | K::Deref => inside(p, c, id),
        _ => single(p, c, id),
    }
}
#[cold]
fn unfit(n: Node) -> Bad { ("unsupported", (n.start, n.end), NOT_IN_CONST.to_string()) }
#[inline(never)]
fn trees(p: &Parser, c: Typed, n: Node) -> Result<Vec<Arc<Tree>>, Bad> {
    let mut out = Vec::with_capacity(n.b as usize);
    for i in n.a..n.a + n.b { out.push(tree(p, c, p.extra[i as usize])?); }
    Ok(out)
}
#[inline(never)]
fn parts(p: &Parser, c: Typed, n: Node, variant: u32) -> Result<Arc<Tree>, Bad> { Ok(Tree::Parts(variant, trees(p, c, n)?).into()) }
#[inline(never)]
fn of_struct(p: &Parser, c: Typed, n: Node) -> Result<Arc<Tree>, Bad> {
    let mut parts = match p.rest_of(n, 0) { Some((rest, _)) => match &**tree(p, c, rest)?.behind() { Tree::Parts(_, v) => v.iter().cloned().enumerate().collect(), _ => return Err(unfit(n)) }, None => vec![] };
    for i in 0..n.b as usize {
        let at = n.a as usize + NAME + i * 4;
        let (k, v) = (p.extra[at + 2] as usize, tree(p, c, p.extra[at + 3])?);
        parts.retain(|p: &(usize, _)| p.0 != k);
        parts.push((k, v));
    }
    parts.sort_by_key(|p| p.0);
    Ok(Tree::Parts(n.c, parts.into_iter().map(|p| p.1).collect()).into())
}
#[inline(never)]
fn field(p: &Parser, c: Typed, n: Node) -> Result<Arc<Tree>, Bad> { taken(&tree(p, c, n.a)?, n) }
fn taken(of: &Arc<Tree>, n: Node) -> Result<Arc<Tree>, Bad> {
    match &**of.behind() { Tree::Parts(NONE, v) => v.get(n.b as usize).cloned().ok_or_else(|| unfit(n)), _ => Err(unfit(n)) }
}
/// What a reference that lasts leads to. What that is a part of lasts as long, so nothing of it is freed.
fn held(p: &Parser, c: Typed, id: u32) -> Result<Arc<Tree>, Bad> {
    let n = p.nodes[id as usize];
    match n.kind {
        K::Field => taken(&held(p, c, n.a)?, n),
        K::Index => pick(held(p, c, n.a)?.behind(), eval(p, c, n.b)?, n),
        _ => tree(p, c, id),
    }
}
#[inline(never)]
fn element(p: &Parser, c: Typed, n: Node) -> Result<Arc<Tree>, Bad> {
    let list = tree(p, c, n.a)?;
    pick(list.behind(), eval(p, c, n.b)?, n)
}
#[inline(never)]
fn pick(list: &Tree, i: u64, n: Node) -> Result<Arc<Tree>, Bad> {
    if let Some(len) = list.len() && i >= len { return Err(("constant-overflow", (n.start, n.end), format!("this index is out of bounds: the len is {len} but the index is {i}"))) }
    Ok(match list {
        Tree::List(v) => v[i as usize].clone(),
        Tree::Repeat(v, _) => v.clone(),
        Tree::Bytes(b) => Tree::Bits(b[i as usize] as u64).into(),
        _ => return Err(unfit(n)),
    })
}
#[inline(never)]
fn chosen(p: &Parser, c: Typed, n: Node) -> Result<Arc<Tree>, Bad> {
    let cond = eval(p, c, n.a)? != 0;
    let parts = (part_of(p, c, n.b, cond)?, part_of(p, c, n.c, !cond)?);
    Ok(if cond { parts.0 } else { parts.1 })
}
#[inline(never)]
fn inside(p: &Parser, c: Typed, id: u32) -> Result<Arc<Tree>, Bad> {
    let n = p.nodes[id as usize];
    if n.kind == K::Deref { return match &*tree(p, c, n.a)? { Tree::Link(t) => Ok(t.clone()), _ => Err(unfit(n)) } }
    if n.op == VEC { return Err(unfit(n)) }
    Ok(Tree::Repeat(tree(p, c, n.a)?, c.len(id)).into())
}
#[inline(never)]
fn single(p: &Parser, c: Typed, id: u32) -> Result<Arc<Tree>, Bad> {
    let n = p.nodes[id as usize];
    Ok(match n.kind {
        K::Str => Tree::Text(p.strs[n.a as usize].clone()).into(),
        K::Table if n.op == 1 => return Err(unfit(n)),
        K::Table => p.trees[n.a as usize].clone(),
        // Keep the identity of shared statics. More complex borrows are
        // checked when reading the result of the constant interpreter.
        K::Ref if n.op & PASS_MUT == 0 => {
            let place = p.nodes[n.a as usize];
            if place.kind != K::Deref { return Err(unfit(n)) }
            let target = p.nodes[place.a as usize];
            if target.kind != K::Table || target.op != 1 { return Err(unfit(n)) }
            p.trees[target.a as usize].clone()
        }
        K::Unit => Tree::Parts(NONE, vec![]).into(),
        K::Nothing => Tree::Parts(0, vec![]).into(),
        // The other ways to build a value have been looked at before.
        K::Ref | K::Array => return Err(unfit(n)),
        _ if is_128_ty(c.ty(id)) => Tree::Bits128(eval128(p, c, id)?).into(),
        _ if c.ty(id) < PRIMS => Tree::Bits(eval(p, c, id)?).into(),
        _ => return Err(unfit(n)),
    })
}
/// The value that rustc makes last for ever if a reference to this checked expression is needed. An error if Pon cannot find
/// it. A number that is too large fails where the expression stands, and what lasts is what is left of it.
#[inline(never)]
pub fn promoted(p: &Parser, c: Typed, id: u32) -> Option<Result<Arc<Tree>, Bad>> {
    if may_last(p, c, id, 0) && !shows_cell(p, c, id) { Some(tree(p, c, id)) } else { None }
}
/// The same without that value, which a type parameter may leave open. In a constant, what stands before `sure` runs in
/// any case.
pub fn lasts(p: &Parser, c: Typed, id: u32, sure: u32) -> bool {
    let n = p.nodes[id as usize];
    let is_open = |m: &Node| (m.kind == K::Long || m.kind == K::Number && m.op == 1) && m.start >= n.start && m.end <= n.end;
    may_last(p, c, id, sure) && !shows_cell(p, c, id) && (sure > 0 || tree(p, c, id).is_ok() || p.nodes.iter().any(is_open))
}
/// Is this closure the one of `format_args!`? That stands for a list that rustc does not keep.
pub fn formats(p: &Parser, n: Node) -> bool { p.raw(n.start + 1, n.end).iter().skip_while(|b| **b <= b' ').take(8).eq(b"__values") }
/// For `sure`: is it only about what Rust does? That knows more kinds of values that last.
pub const IN_RUST: u32 = 1;
/// `sure` is 0 outside of a constant. Before it there may be calls, all of a `const fn`, and other statements.
fn may_last(p: &Parser, c: Typed, id: u32, sure: u32) -> bool {
    let n = p.nodes[id as usize];
    let may = |id: u32| may_last(p, c, id, sure);
    // Something must be left that goes away.
    if matches!(n.kind, K::Struct | K::Variant) && c.tt.as_struct(c.ty(id)).is_some_and(|s| s.marked()) { return false }
    let all = |a: u32, count: u32| (a..a + count).all(|i| may(p.extra[i as usize]));
    match n.kind {
        K::Bool if n.op != 0 => false,
        K::Table | K::Long | K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Number | K::Nothing | K::Unit => true,
        K::Tuple | K::Variant => all(n.a, n.b),
        K::Array => n.op != VEC && all(n.a, n.b),
        K::Repeat => n.op != VEC && (sure > 0 && c.len(id) == 0 || may(n.a)),
        K::Struct => p.rest_of(n, 0).is_none_or(|r| may(r.0)) && (0..n.b).all(|i| may(p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize])),
        K::Neg | K::Not | K::Cast => may(n.a),
        K::Field => !c.tt.is_ref(c.ty(n.a)) && may(n.a),
        // It must be sure that there is such an element, whatever a type parameter stands for.
        K::Index => c.tt.get(c.ty(n.a)).is_some_and(|d| d.kind == Kind::Array && !is_open(d.len)) && matches!(p.nodes[n.b as usize].kind, K::Lit | K::Const) && eval(p, c, n.b).is_ok_and(|i| i < c.len(n.a)) && may(n.a),
        K::Ref => n.op & PASS_MUT == 0 && may(n.a) && !shows_cell(p, c, n.a),
        K::Bin => {
            let mut left = id;
            while p.nodes[left as usize].kind == K::Bin {
                let m = p.nodes[left as usize];
                let divides = [BinOp::Div as u8, BinOp::Rem as u8].contains(&m.op) && !is_float_ty(c.ty(left));
                if !may(m.b) || divides && !is_safe(p, c, m) { return false }
                left = m.a;
            }
            may(left)
        }
        K::Block => (sure > 0 || n.b == 0) && n.c != NONE && may(n.c),
        // What gives a value only in one place is as good as that value.
        K::If | K::Match | K::Loop if sure > 0 => {
            let mut from = match n.kind {
                K::If => vec![n.b, n.c],
                K::Match => (0..n.c).map(|i| p.extra[(n.b + i * 3 + 2) as usize]).collect(),
                _ => {
                    let inside = |m: &Node, n: &Node| n.start <= m.start && m.end <= n.end;
                    let loops: Vec<&Node> = p.nodes.iter().filter(|m| matches!(m.kind, K::Loop | K::While | K::For) && inside(m, &n) && !(m.kind == K::Loop && m.a == n.a)).collect();
                    p.nodes.iter().filter(|m| m.kind == K::Break && inside(m, &n) && loops.iter().filter(|l| inside(m, l)).count() as u32 == m.b).map(|m| m.a).collect()
                }
            };
            from.retain(|v| *v == NONE || !leaves(p, c, *v));
            from.len() == 1 && from[0] != NONE && may(from[0])
        }
        K::Closure if sure == IN_RUST => c.tt.as_struct(c.ty(id)).is_some_and(|s| s.count == 0) && !formats(p, n),
        K::Point if sure == IN_RUST => may(n.a),
        K::Call if sure == IN_RUST && crate::is_std(SymId(n.a)) && c.tt.sigs.name(SymId(n.a)).starts_with("range") => all(n.b, n.c),
        K::Call | K::Method if n.start < sure => {
            let t = c.ty(id);
            !c.tt.owns(c.vars, t) && !c.tt.holds_cell(c.vars, t) && (n.kind == K::Call || may(n.a)) && all(n.b, n.c)
        }
        _ => false,
    }
}
/// Does this expression never give a value, because it goes elsewhere?
fn leaves(p: &Parser, c: Typed, id: u32) -> bool {
    let n = p.nodes[id as usize];
    c.vars.find(c.tys[id as usize]) == NEVER || match n.kind {
        K::Return | K::Break | K::Continue | K::Panic => true,
        K::Block => if n.c != NONE { leaves(p, c, n.c) } else { n.b > 0 && leaves(p, c, p.extra[(n.a + n.b - 1) as usize]) },
        K::If => n.c != NONE && leaves(p, c, n.b) && leaves(p, c, n.c),
        _ => false,
    }
}
/// Is it sure that this division does not fail? For that, rustc wants to see the numbers themselves, and does not calculate.
fn is_safe(p: &Parser, c: Typed, n: Node) -> bool {
    let t = c.ty(n.a);
    // A reference to a number, or a type of the program or a parameter, is no number itself.
    if !is_int_ty(t) { return false }
    let number = |id: u32| {
        let n = p.nodes[id as usize];
        let is = matches!(n.kind, K::Lit | K::Const) || n.kind == K::Neg && p.nodes[n.a as usize].kind == K::Lit;
        if is { eval128(p, c, id).ok() } else { None }
    };
    let (most, signed) = limit128(t);
    // Of the numbers below 0 only -1 can fail, with the least of all.
    number(n.b).is_some_and(|v| v != 0 && (!signed || v != most * 2 + 1 || number(n.a).is_some_and(|v| v != most + 1)))
}
/// Could there be a cell in this value? rustc does not look at what a call gives, only at its type, and the same for the
/// constants of traits. Something that has to go away counts too: a reference to that does not last for ever either.
pub fn shows_cell(p: &Parser, c: Typed, id: u32) -> bool { cell_in(p, c, id, &mut vec![]) }
/// `seen`: the variables that were looked at, or are, as in `x = x`.
fn cell_in(p: &Parser, c: Typed, id: u32, seen: &mut Vec<u32>) -> bool {
    let t = c.ty(id);
    if !c.tt.may_hold_cell(c.vars, t) && !c.tt.owns(c.vars, t) { return false }
    if c.tt.as_struct(t).is_some_and(|s| s.marked()) { return true }
    let n = p.nodes[id as usize];
    let mut shows = |id: u32| cell_in(p, c, id, seen);
    match n.kind {
        K::Nothing => false,
        K::Table if n.op == 0 => c.tt.sigs.shows_cell(SymId(n.c)),
        K::Long => c.tt.sigs.shows_cell(SymId(n.c)),
        K::Tuple | K::Variant => (n.a..n.a + n.b).any(|i| shows(p.extra[i as usize])),
        K::Array if n.op != VEC => (n.a..n.a + n.b).any(|i| shows(p.extra[i as usize])),
        K::Repeat if n.op != VEC => c.len(id) > 0 && shows(n.a),
        K::Struct => p.rest_of(n, 0).is_some_and(|r| shows(r.0)) || (0..n.b).any(|i| shows(p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize])),
        K::Field => shows(n.a),
        K::Block if n.c != NONE => shows(n.c),
        K::If if n.c != NONE => shows(n.b) || shows(n.c),
        K::Match => (0..n.c).any(|i| shows(p.extra[(n.b + i * 3 + 2) as usize])),
        // The values that a variable gets, if all are seen.
        K::Path if seen.contains(&n.c) => false,
        K::Path => variable_in(p, c, n.c, seen),
        _ => true,
    }
}
/// The same for what a variable may hold.
pub fn variable_shows(p: &Parser, c: Typed, var: u32) -> bool { variable_in(p, c, var, &mut vec![]) }
fn variable_in(p: &Parser, c: Typed, var: u32, seen: &mut Vec<u32>) -> bool {
    seen.push(var);
    let is = |id: u32| { let of = p.nodes[whole_of(p, id) as usize]; of.kind == K::Path && of.c == var };
    let mut shows = |m: &Node| match m.kind {
        K::Let if m.c == var && m.b != NONE => cell_in(p, c, m.b, seen),
        K::Assign if is(m.a) => cell_in(p, c, m.b, seen),
        K::Ref => m.op & PASS_MUT != 0 && is(m.a),
        // Others may change it, as `replace` does.
        K::Method => !matches!(m.op, method::BY_VALUE | method::BY_REF | method::LEN | method::IS_EMPTY | method::IS_SOME | method::IS_NONE | method::IS_OK | method::IS_ERR | method::AS_REF | method::UNWRAP | method::EXPECT) && is(m.a),
        _ => false,
    };
    !p.nodes.iter().any(|l| l.kind == K::Let && l.c == var) || p.nodes.iter().any(&mut shows)
}
/// Is there a cell in this value of type `t`, so that it can change?
pub fn has_cell(tt: &Types, vars: &Vars, t: Tv, tree: &Tree) -> bool {
    let t = vars.settle(t);
    if !tt.holds_cell(vars, t) { return false }
    let any = |v: &[Arc<Tree>], types: &mut dyn Iterator<Item = Tv>| v.iter().zip(types).any(|(v, t)| has_cell(tt, vars, t, v));
    match (tree, tt.get(t)) {
        (Tree::Parts(way, v), _) if let Some(s) = tt.as_struct(t) && !is_cell(s.sym, tt.sigs) => {
            let first = if *way == NONE { 0 } else { tt.variants_of(s)[*way as usize].first };
            any(v, &mut tt.fields_of(s)[first as usize..].iter().map(|f| f.ty))
        }
        (Tree::Parts(way, v), Some(d)) if d.kind.is_compound() => any(v, &mut tt.parts_of(d)[if d.kind == Kind::Result { *way as usize } else { 0 }..].iter().copied()),
        (Tree::List(v), Some(d)) => v.iter().any(|v| has_cell(tt, vars, d.elem, v)),
        (Tree::Repeat(v, n), Some(d)) => *n > 0 && has_cell(tt, vars, d.elem, v),
        _ => true,
    }
}
fn part_of(p: &Parser, c: Typed, id: u32, runs: bool) -> Result<Arc<Tree>, Bad> { tree(p, c, id).map_err(|bad| never_runs(bad, runs)) }

/// Evaluate a checked expression of a single-scalar primitive type.
pub fn eval(p: &Parser, c: Typed, id: u32) -> Result<u64, Bad> {
    eval128(p, c, id).map(|v| v as u64)
}

/// Evaluate a checked expression of any primitive type (including `i128` / `u128`).
pub fn eval128(p: &Parser, c: Typed, id: u32) -> Result<u128, Bad> {
    let n = p.nodes[id as usize];
    let at = (n.start, n.end);
    let t = c.ty(id);
    let ty = scalar(t);
    Ok(match n.kind {
        K::Lit => {
            let v = p.lit_value(n);
            if is_128_ty(t) { v } else { mask(t, v as u64) as u128 }
        }
        K::Number if n.op == 0 => (n.a as u64 | (n.b as u64) << 32) as u128,
        K::Float | K::Const => p.lit_value(n),
        K::Bool if n.op == IS_DEBUG => return Err(("unsupported", at, "`cfg!(debug_assertions)` is not supported in a constant".into())),
        K::Bool | K::Char => n.a as u128,
        K::Not | K::Neg => unary(p, c, id, eval128(p, c, n.a)?)?,
        K::Bin => {
            // A long chain leans left, so walk that side in a loop.
            let mut spine = vec![];
            let mut left = id;
            while p.nodes[left as usize].kind == K::Bin { spine.push(left); left = p.nodes[left as usize].a }
            let mut v = eval128(p, c, left)?;
            for m in spine.into_iter().rev() { v = binary(p, c, m, v)? }
            v
        }
        K::And => { let v = eval128(p, c, n.a)?; v & part(p, c, n.b, v != 0)? }
        K::Or => { let v = eval128(p, c, n.a)?; v | part(p, c, n.b, v == 0)? }
        K::Cast => if let Some(s) = c.tt.as_struct(c.ty(n.a)) && s.variants.is_some() && s.count == 0 {
            let Tree::Parts(way, _) = &*tree(p, c, n.a)? else { return Err(("unsupported", at, NOT_IN_CONST.into())) };
            let num = c.tt.variants_of(s)[*way as usize].number;
            if is_128_ty(t) {
                if machine(c.tt.numbers_of(s)).is_signed() { num as i64 as i128 as u128 } else { num as u128 }
            } else { mask(t, num) as u128 }
        } else { cast128(c.ty(n.a), t, eval128(p, c, n.a)?) },
        K::If if n.c != NONE => {
            let cond = eval128(p, c, n.a)? != 0;
            let (yes, no) = (part(p, c, n.b, cond)?, part(p, c, n.c, !cond)?);
            if cond { yes } else { no }
        }
        K::Block if n.b == 0 && n.c != NONE => eval128(p, c, n.c)?,
        K::Method if n.op < method::WRAPPING => {
            let (a, b) = (eval128(p, c, n.a)?, eval128(p, c, p.extra[n.b as usize])?);
            if is_128_ty(t) {
                match n.op { 0 => a.wrapping_add(b), 1 => a.wrapping_sub(b), _ => a.wrapping_mul(b) }
            } else {
                let (a, b) = (wide(ty, a as u64), wide(ty, b as u64));
                mask(t, match n.op { 0 => a.wrapping_add(b), 1 => a.wrapping_sub(b), _ => a.wrapping_mul(b) } as u64) as u128
            }
        }
        K::Method if n.op == method::LEN && !is_lost(p, c, n.a) && let Some(len) = tree(p, c, n.a)?.behind().len() => len as u128,
        K::Field | K::Index | K::Deref | K::Table => match &*tree(p, c, id)? {
            Tree::Bits(b) => *b as u128,
            Tree::Bits128(b) => *b,
            _ => return Err(("unsupported", at, NOT_IN_CONST.into())),
        },
        _ => return Err(("unsupported", at, NOT_IN_CONST.into())),
    })
}

const NOT_IN_CONST: &str = "this is not supported in constants; compute it in a function at run time instead";

/// Evaluate a part that Rust evaluates only if `runs`. rustc has checks of its
/// own for the other parts, which differ between kinds of constants.
fn part(p: &Parser, c: Typed, id: u32, runs: bool) -> Result<u128, Bad> {
    eval128(p, c, id).map_err(|bad| never_runs(bad, runs))
}
fn never_runs(bad: Bad, runs: bool) -> Bad { if runs { bad } else { ("unsupported", bad.1, format!("{}, in a part that never runs; leave it out", bad.2)) } }

/// The `!` or `-` at `id`, given its operand.
pub fn unary(p: &Parser, c: Typed, id: u32, v: u128) -> Result<u128, Bad> {
    let (n, t) = (p.nodes[id as usize], c.ty(id));
    if n.kind == K::Not { return Ok(if is_128_ty(t) { !v } else { mask(t, !v as u64) as u128 }) }
    if t == F64 { return Ok((v as u64 ^ 1 << 63) as u128) }
    if t == F32 { return Ok((v as u64 ^ 1 << 31) as u128) }
    // A reference to it, as in `&-5`: the value is the same.
    if !is_int_ty(t) && !is_128_ty(t) { return Ok(v) }
    let (least, back) = if is_128_ty(t) { (1 << 127, v.wrapping_neg()) } else { (mask(t, 1 << (scalar(t).bits() - 1)) as u128, mask(t, (v as u64).wrapping_neg()) as u128) };
    // For a literal, the sign belongs to the number.
    if v != least || p.nodes[n.a as usize].kind == K::Lit { return Ok(back) }
    c.cut(back, ("constant-overflow", (n.start, n.end), format!("this negation overflows `{}`", crate::item::prim_name(t))))
}

/// The operation at `id`, given its left operand.
fn binary(p: &Parser, c: Typed, id: u32, l: u128) -> Result<u128, Bad> {
    let n = p.nodes[id as usize];
    if c.ty(n.a) >= STRUCT { return Err(unfit(n)) }
    of_two(c, n, l, eval128(p, c, n.b)?)
}
/// The operation `n`, given both operands.
pub fn of_two(c: Typed, n: Node, l: u128, r: u128) -> Result<u128, Bad> {
    let t = c.ty(n.a);
    let bad = |m: String| Err(("constant-overflow", (n.start, n.end), m));
    if t == F64 {
        let (a, b) = (f64::from_bits(l as u64), f64::from_bits(r as u64));
        if n.op >= CMP { return Ok(holds(n.op, a.partial_cmp(&b)) as u128) }
        return Ok(match n.op { 0 => a + b, 1 => a - b, 2 => a * b, 3 => a / b, _ => a % b }.to_bits() as u128);
    }
    if t == F32 {
        let (a, b) = (f32::from_bits(l as u32), f32::from_bits(r as u32));
        if n.op >= CMP { return Ok(holds(n.op, a.partial_cmp(&b)) as u128) }
        return Ok(match n.op { 0 => a + b, 1 => a - b, 2 => a * b, 3 => a / b, _ => a % b }.to_bits() as u128);
    }
    if is_128_ty(t) {
        let signed = t == I128;
        if n.op >= CMP {
            let ord = if signed { (l as i128).cmp(&(r as i128)) } else { l.cmp(&r) };
            return Ok(holds(n.op, Some(ord)) as u128);
        }
        let ov = || ("constant-overflow", (n.start, n.end), format!("this overflows `{}`", crate::item::prim_name(t)));
        return Ok(match n.op {
            0..=2 => {
                let (v, over) = if signed {
                    let (l, r) = (l as i128, r as i128);
                    let (v, over) = match n.op { 0 => l.overflowing_add(r), 1 => l.overflowing_sub(r), _ => l.overflowing_mul(r) };
                    (v as u128, over)
                } else { match n.op { 0 => l.overflowing_add(r), 1 => l.overflowing_sub(r), _ => l.overflowing_mul(r) } };
                if over { c.cut(v, ov())? } else { v }
            }
            3 | 4 if r == 0 => return bad("this divides by zero".into()),
            3 => if signed { (l as i128).checked_div(r as i128).ok_or_else(ov)? as u128 } else { l / r },
            4 => if signed { (l as i128).checked_rem(r as i128).ok_or_else(ov)? as u128 } else { l % r },
            5 => l & r,
            6 => l | r,
            7 => l ^ r,
            _ => {
                let bt = c.ty(n.b);
                let by = if is_128_ty(bt) { r as i128 } else { wide(scalar(bt), r as u64) };
                let shift = if (0..128).contains(&by) { by as u32 } else {
                    c.cut(by as u32 & 127, ("constant-overflow", (n.start, n.end), format!("this shifts by {by}, but a `{}` has 128 bits", crate::item::prim_name(t))))?
                };
                if n.op == 8 { l << shift } else if signed { ((l as i128) >> shift) as u128 } else { l >> shift }
            }
        });
    }
    let ty = scalar(t);
    let (a, b) = (wide(ty, l as u64), wide(ty, r as u64));
    if n.op >= CMP { return Ok(holds(n.op, Some(a.cmp(&b))) as u128) }
    let v = match n.op {
        0 => a + b,
        1 => a - b,
        // Two u64 may exceed an i128, but then they do not fit either.
        2 if c.wraps.is_some() && a.checked_mul(b).is_none() => return c.cut(mask(t, (l as u64).wrapping_mul(r as u64)) as u128, ("", (0, 0), String::new())),
        2 => a.saturating_mul(b),
        3 | 4 if b == 0 => return bad("this divides by zero".into()),
        3 => a / b,
        // MIN % -1 overflows, as the division does.
        4 if b == -1 && ty.is_signed() && a == -(1 << (ty.bits() - 1)) => 1 << 64,
        4 => a % b,
        5 => return Ok((l as u64 & r as u64) as u128),
        6 => return Ok((l as u64 | r as u64) as u128),
        7 => return Ok((l as u64 ^ r as u64) as u128),
        _ => {
            let bt = c.ty(n.b);
            let by = if is_128_ty(bt) { r as i128 } else { wide(scalar(bt), r as u64) };
            let b = if (0..ty.bits() as i128).contains(&by) { by } else {
                c.cut(by & (ty.bits() as i128 - 1), ("constant-overflow", (n.start, n.end), format!("this shifts by {by}, but a `{}` has {} bits", crate::item::prim_name(t), ty.bits())))?
            };
            if n.op == 8 { return Ok(mask(t, (l as u64) << b) as u128) }
            a >> b
        }
    };
    let bits = mask(t, v as u64);
    if wide(ty, bits) == v { Ok(bits as u128) } else { c.cut(bits as u128, ("constant-overflow", (n.start, n.end), format!("this overflows `{}`", crate::item::prim_name(t)))) }
}

/// Does the comparison `op` hold? `o` is None if one side is NaN.
fn holds(op: u8, o: Option<Ordering>) -> u64 {
    use Ordering::*;
    (match op - CMP {
        0 => o == Some(Equal),
        1 => o != Some(Equal),
        2 => o == Some(Less),
        3 => matches!(o, Some(Less | Equal)),
        4 => o == Some(Greater),
        _ => matches!(o, Some(Greater | Equal)),
    }) as u64
}

pub fn cast128(from: Tv, to: Tv, v: u128) -> u128 {
    if is_128_ty(from) || is_128_ty(to) {
        if is_128_ty(from) && is_128_ty(to) { return v }
        if is_128_ty(from) {
            return match to {
                F64 => (if from == I128 { v as i128 as f64 } else { v as f64 }).to_bits() as u128,
                F32 => (if from == I128 { v as i128 as f32 } else { v as f32 }).to_bits() as u128,
                _ => mask(to, v as u64) as u128,
            };
        }
        return match from {
            F64 => if to == I128 { (f64::from_bits(v as u64) as i128) as u128 } else { f64::from_bits(v as u64) as u128 },
            F32 => if to == I128 { (f32::from_bits(v as u32) as i128) as u128 } else { f32::from_bits(v as u32) as u128 },
            _ => wide(scalar(from), v as u64) as u128,
        };
    }
    cast(from, to, v as u64) as u128
}

fn cast(from: Tv, to: Tv, v: u64) -> u64 {
    let (f, t) = (scalar(from), scalar(to));
    match (f, t) {
        (Ty::F64, Ty::F64) | (Ty::F32, Ty::F32) => v,
        (Ty::F32, Ty::F64) => (f32::from_bits(v as u32) as f64).to_bits(),
        (Ty::F64, Ty::F32) => (f64::from_bits(v) as f32).to_bits() as u64,
        (Ty::F64, _) => {
            // Saturates, and turns NaN into 0, as `as` does.
            let (max, signed) = limit(to);
            let x = f64::from_bits(v) as i128;
            mask(to, x.clamp(if signed { -(max as i128) - 1 } else { 0 }, max as i128) as u64)
        }
        (Ty::F32, _) => {
            let (max, signed) = limit(to);
            let x = f32::from_bits(v as u32) as i128;
            mask(to, x.clamp(if signed { -(max as i128) - 1 } else { 0 }, max as i128) as u64)
        }
        (_, Ty::F64) => (if f.is_signed() { wide(f, v) as i64 as f64 } else { v as f64 }).to_bits(),
        (_, Ty::F32) => (if f.is_signed() { wide(f, v) as i64 as f32 } else { v as f32 }).to_bits() as u64,
        _ => mask(to, wide(f, v) as u64),
    }
}
