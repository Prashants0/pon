//! The values of constants and array lengths. Everything in an expression is
//! evaluated, also what would never run, so an error anywhere refuses it.
use crate::builtin as method;
use crate::check::{Checker, scalar};
use crate::parse::*;
use crate::types::*;
use crate::diag;
use crate::instance::{NOBODY, is_cell};
use crate::modules::NOWHERE;
use crate::run::Stop;
use pon_ir::{BinOp, Diag, SymId, Ty};
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

/// The types of an expression.
#[derive(Clone, Copy)]
pub struct Typed<'t, 's> { pub tys: &'t [Tv], pub vars: &'t Vars, pub tt: &'t Types<'s> }
impl Typed<'_, '_> {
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
        for u in &w.uses { tt.used(*u) }
        return Ok(tt.keep_tree(ty, &w.is));
    }
    // The names in the length of an array begin at the root of the file.
    let home = tt.sigs.modules().map_or(0, |m| if length { NOWHERE } else { m.home_of(if of == NOBODY { owner } else { tt.sigs.name(of) }) });
    let home = std::mem::replace(&mut tt.home, home);
    let r = value_here(tt, text, ty, (owner, of));
    tt.home = home;
    r
}
fn value_here(tt: &mut Types, text: &str, ty: Tv, (owner, of): (&str, SymId)) -> Result<u64, (Vec<Diag>, Trouble)> {
    let mut p = Parser::new(text, Some(owner).filter(|o| !o.is_empty()));
    p.scope.mods = tt.modules();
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
    let typed = Typed { tys: &checked.tys, vars: &checked.vars, tt };
    let bad = |(code, at, msg): Bad| (vec![diag(code, at.0, at.1, msg)], Trouble::Blocked);
    if of != NOBODY && typed.tt.holds_cell(typed.vars, ty) { typed.tt.sigs.keep_cell(of, shows_cell(&p, typed, e)) }
    let found = if is_single(ty) { eval(&p, typed, e).map(|b| Tree::Bits(b).into()) } else { tree(&p, typed, e) };
    match found {
        Ok(v) => Ok(tt.keep_tree(ty, &v)),
        // It takes more than looking at it.
        Err((code, ..)) if code == "unsupported" && !p.nodes.iter().any(|n| n.kind == K::Number) => ran(tt, text, ty, (owner, of)),
        Err(e) => Err(bad(e)),
    }
}
/// The same by running it like a function.
#[inline(never)]
pub fn ran(tt: &mut Types, text: &str, ty: Tv, (owner, of): (&str, SymId)) -> Result<u64, (Vec<Diag>, Trouble)> {
    let mut diags = vec![];
    let v = tt.sigs.worth(of, |m| {
        let low = crate::of_value(text, ty, owner, tt).map_err(|d| { diags = d; Stop::Blocked })?;
        m.uses.extend(low.uses);
        m.value(Rc::new(low.ir), tt, ty)
    });
    let v = v.map_err(|s| match s.trouble() {
        Trouble::Report(code, m, _) => (vec![diag(code, 0, text.len() as u32, m)], Trouble::Blocked),
        t => (diags, t),
    })?;
    for u in &v.uses { tt.used(*u) }
    Ok(tt.keep_tree(ty, &v.is))
}

/// The length in an array type, or another number of type `ty` in a type. Its place is lost, so an error is
/// reported for the type.
pub fn length(tt: &mut Types, text: &str, ty: Tv, owner: &str) -> Result<u64, Trouble> {
    value_in(tt, text, ty, (owner, NOBODY), true).map_err(|(diags, t)| match diags.into_iter().next() {
        Some(d) => Trouble::Report(d.code, format!("in the length: {}", d.message), None),
        // Each declaration may be shallow enough, and only this use of the last one too deep.
        None if tt.starts_too_deep() => Trouble::Report("too-deep", TOO_DEEP.into(), None),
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
    if !is_int_ty(t) || is_128_ty(t) { return None }
    let (max, signed) = limit(t);
    match name { b"MAX" => Some(max), b"MIN" => Some(if signed { max + 1 } else { 0 }), _ => None }
}

/// What `std::f64::consts` has.
pub fn of_f64(name: &[u8]) -> Option<f64> {
    use std::f64::consts::*;
    Some(match name {
        b"PI" => PI, b"TAU" => TAU, b"E" => E, b"SQRT_2" => SQRT_2, b"LN_2" => LN_2, b"LN_10" => LN_10, b"LOG2_E" => LOG2_E, b"LOG2_10" => LOG2_10, b"LOG10_E" => LOG10_E, b"LOG10_2" => LOG10_2,
        b"FRAC_PI_2" => FRAC_PI_2, b"FRAC_PI_3" => FRAC_PI_3, b"FRAC_PI_4" => FRAC_PI_4, b"FRAC_PI_6" => FRAC_PI_6, b"FRAC_PI_8" => FRAC_PI_8,
        b"FRAC_1_PI" => FRAC_1_PI, b"FRAC_2_PI" => FRAC_2_PI, b"FRAC_1_SQRT_2" => FRAC_1_SQRT_2, b"FRAC_2_SQRT_PI" => FRAC_2_SQRT_PI,
        _ => return None,
    })
}

/// What `std::f32::consts` has.
pub fn of_f32(name: &[u8]) -> Option<f32> {
    use std::f32::consts::*;
    Some(match name {
        b"PI" => PI, b"TAU" => TAU, b"E" => E, b"SQRT_2" => SQRT_2, b"LN_2" => LN_2, b"LN_10" => LN_10, b"LOG2_E" => LOG2_E, b"LOG2_10" => LOG2_10, b"LOG10_E" => LOG10_E, b"LOG10_2" => LOG10_2,
        b"FRAC_PI_2" => FRAC_PI_2, b"FRAC_PI_3" => FRAC_PI_3, b"FRAC_PI_4" => FRAC_PI_4, b"FRAC_PI_6" => FRAC_PI_6, b"FRAC_PI_8" => FRAC_PI_8,
        b"FRAC_1_PI" => FRAC_1_PI, b"FRAC_2_PI" => FRAC_2_PI, b"FRAC_1_SQRT_2" => FRAC_1_SQRT_2, b"FRAC_2_SQRT_PI" => FRAC_2_SQRT_PI,
        _ => return None,
    })
}

/// The bits of `v` as a number of type `ty`.
pub fn wide(ty: Ty, v: u64) -> i128 {
    let up = 64 - ty.bits();
    if ty.is_signed() { ((v << up) as i64 >> up) as i128 } else { v as i128 }
}

/// Evaluate a checked expression of any type.
/// Is this made here, only to take a part of it, and must the rest be freed? Whether that can be is not seen here.
fn is_lost(p: &Parser, c: Typed, mut id: u32) -> bool {
    while p.nodes[id as usize].kind == K::Ref { id = p.nodes[id as usize].a }
    !matches!(p.nodes[id as usize].kind, K::Table | K::Nothing | K::Field | K::Index | K::Deref | K::Path) && { let t = c.ty(id); t >= STRUCT && c.tt.owns(c.vars, t) }
}
fn tree(p: &Parser, c: Typed, id: u32) -> Result<Arc<Tree>, Bad> {
    let n = p.nodes[id as usize];
    let at = (n.start, n.end);
    let no = || ("unsupported", at, "this is not supported in constants".to_string());
    let list = |a: u32, count: u32| -> Result<Vec<Arc<Tree>>, Bad> {
        let mut out = Vec::with_capacity(count as usize);
        for i in a..a + count { out.push(tree(p, c, p.extra[i as usize])?); }
        Ok(out)
    };
    let part = match n.kind { K::Field | K::Index => n.a, K::Struct => p.rest_of(n, 0).map_or(NONE, |r| r.0), _ => NONE };
    if part != NONE && is_lost(p, c, part) { return Err(no()) }
    Ok(match n.kind {
        K::Str => Tree::Text(p.strs[n.a as usize].clone()).into(),
        K::Table if n.op == 1 => return Err(no()),
        K::Table => p.trees[n.a as usize].clone(),
        K::Ref if n.op & PASS_MUT != 0 => return Err(no()),
        // Keep the identity of shared statics. More complex borrows are
        // checked when reading the result of the constant interpreter.
        K::Ref if c.tt.holds_cell(c.vars, c.ty(n.a)) => {
            let place = p.nodes[n.a as usize];
            if place.kind != K::Deref { return Err(no()) }
            let target = p.nodes[place.a as usize];
            if target.kind != K::Table || target.op != 1 { return Err(no()) }
            p.trees[target.a as usize].clone()
        }
        K::Ref => Tree::Link(tree(p, c, n.a)?).into(),
        K::Deref => match &*tree(p, c, n.a)? { Tree::Link(t) => t.clone(), _ => return Err(no()) },
        K::Unit => Tree::Parts(NONE, vec![]).into(),
        K::Nothing => Tree::Parts(0, vec![]).into(),
        K::Tuple => Tree::Parts(NONE, list(n.a, n.b)?).into(),
        K::Variant => Tree::Parts(n.c, list(n.a, n.b)?).into(),
        K::Array if n.op != VEC => Tree::List(list(n.a, n.b)?).into(),
        K::Repeat if n.op != VEC => Tree::Repeat(tree(p, c, n.a)?, c.len(id)).into(),
        K::Struct => {
            let mut parts = match p.rest_of(n, 0) { Some((rest, _)) => match &**tree(p, c, rest)?.behind() { Tree::Parts(_, v) => v.iter().cloned().enumerate().collect(), _ => return Err(no()) }, None => vec![] };
            for i in 0..n.b as usize {
                let at = n.a as usize + NAME + i * 4;
                let (k, v) = (p.extra[at + 2] as usize, tree(p, c, p.extra[at + 3])?);
                parts.retain(|p: &(usize, _)| p.0 != k);
                parts.push((k, v));
            }
            parts.sort_by_key(|p| p.0);
            Tree::Parts(n.c, parts.into_iter().map(|p| p.1).collect()).into()
        }
        K::Field => match &**tree(p, c, n.a)?.behind() { Tree::Parts(NONE, v) => v.get(n.b as usize).cloned().ok_or_else(no)?, _ => return Err(no()) },
        K::Index => {
            let (list, i) = (tree(p, c, n.a)?.behind().clone(), eval(p, c, n.b)?);
            if let Some(len) = list.len() && i >= len { return Err(("constant-overflow", at, format!("this index is out of bounds: the len is {len} but the index is {i}"))) }
            match &*list {
                Tree::List(v) => v[i as usize].clone(),
                Tree::Repeat(v, _) => v.clone(),
                Tree::Bytes(b) => Tree::Bits(b[i as usize] as u64).into(),
                _ => return Err(no()),
            }
        }
        K::If if n.c != NONE => {
            let cond = eval(p, c, n.a)? != 0;
            let parts = (part_of(p, c, n.b, cond)?, part_of(p, c, n.c, !cond)?);
            if cond { parts.0 } else { parts.1 }
        }
        K::Block if n.b == 0 && n.c != NONE => tree(p, c, n.c)?,
        _ if is_128_ty(c.ty(id)) => Tree::Bits128(eval128(p, c, id)?).into(),
        _ if c.ty(id) < PRIMS => Tree::Bits(eval(p, c, id)?).into(),
        _ => return Err(no()),
    })
}
/// The value that rustc makes last for ever if a reference to this checked expression is needed.
#[inline(never)]
pub fn promoted(p: &Parser, c: Typed, id: u32) -> Option<Arc<Tree>> {
    if may_last(p, c, id, 0) && !shows_cell(p, c, id) { tree(p, c, id).ok() } else { None }
}
/// The same without that value, which a type parameter may leave open. In a constant, what stands before `sure` runs in
/// any case.
pub fn lasts(p: &Parser, c: Typed, id: u32, sure: u32) -> bool {
    let n = p.nodes[id as usize];
    let is_open = |m: &Node| (m.kind == K::Long || m.kind == K::Number && m.op == 1) && m.start >= n.start && m.end <= n.end;
    may_last(p, c, id, sure) && !shows_cell(p, c, id) && (sure > 0 || tree(p, c, id).is_ok() || p.nodes.iter().any(is_open))
}
/// `sure` is 0 outside of a constant. Before it there may be calls, all of a `const fn`, and other statements.
fn may_last(p: &Parser, c: Typed, id: u32, sure: u32) -> bool {
    let n = p.nodes[id as usize];
    let may = |id: u32| may_last(p, c, id, sure);
    // Something must be left that goes away.
    if matches!(n.kind, K::Struct | K::Variant) && c.tt.as_struct(c.ty(id)).is_some_and(|s| s.marked()) { return false }
    let all = |a: u32, count: u32| (a..a + count).all(|i| may(p.extra[i as usize]));
    match n.kind {
        K::Table | K::Long | K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Number | K::Nothing | K::Unit => true,
        K::Tuple | K::Variant => all(n.a, n.b),
        K::Array => n.op != VEC && all(n.a, n.b),
        K::Repeat => n.op != VEC && may(n.a),
        K::Struct => p.rest_of(n, 0).is_none_or(|r| may(r.0)) && (0..n.b).all(|i| may(p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize])),
        K::Neg | K::Not | K::Cast => may(n.a),
        K::Field => !c.tt.is_ref(c.ty(n.a)) && may(n.a),
        K::Index => c.tt.get(c.ty(n.a)).is_some_and(|d| d.kind == Kind::Array) && matches!(p.nodes[n.b as usize].kind, K::Lit | K::Const) && may(n.a),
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
        K::Call | K::Method if n.start < sure => {
            let t = c.ty(id);
            !c.tt.owns(c.vars, t) && !c.tt.holds_cell(c.vars, t) && (n.kind == K::Call || may(n.a)) && all(n.b, n.c)
        }
        _ => false,
    }
}
/// Is it sure that this division does not fail? For that, rustc wants to see the numbers themselves, and does not calculate.
fn is_safe(p: &Parser, c: Typed, n: Node) -> bool {
    let t = c.ty(n.a);
    // That of a reference is a function that is called.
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
/// constants of traits.
pub fn shows_cell(p: &Parser, c: Typed, id: u32) -> bool {
    if !c.tt.may_hold_cell(c.vars, c.ty(id)) { return false }
    let n = p.nodes[id as usize];
    let in_any = |a: u32, count: u32| (a..a + count).any(|i| shows_cell(p, c, p.extra[i as usize]));
    match n.kind {
        K::Nothing => false,
        K::Table if n.op == 0 => c.tt.sigs.shows_cell(SymId(n.c)),
        K::Long => c.tt.sigs.shows_cell(SymId(n.c)),
        K::Tuple | K::Variant => in_any(n.a, n.b),
        K::Array if n.op != VEC => in_any(n.a, n.b),
        K::Repeat if n.op != VEC => c.len(id) > 0 && shows_cell(p, c, n.a),
        K::Struct => p.rest_of(n, 0).is_some_and(|r| shows_cell(p, c, r.0)) || (0..n.b).any(|i| shows_cell(p, c, p.extra[(n.a + NAME as u32 + i * 4 + 3) as usize])),
        K::Field => shows_cell(p, c, n.a),
        K::Block if n.c != NONE => shows_cell(p, c, n.c),
        K::If if n.c != NONE => shows_cell(p, c, n.b) || shows_cell(p, c, n.c),
        K::Match => (0..n.c).any(|i| shows_cell(p, c, p.extra[(n.b + i * 3 + 2) as usize])),
        // The values that a variable gets, if all are seen.
        K::Path => {
            let is = |id: u32| { let of = p.nodes[whole_of(p, id) as usize]; of.kind == K::Path && of.c == n.c };
            let shows = |m: &Node| match m.kind {
                K::Let if m.c == n.c && m.b != NONE => shows_cell(p, c, m.b),
                K::Assign if is(m.a) => shows_cell(p, c, m.b),
                K::Ref => m.op & PASS_MUT != 0 && is(m.a),
                _ => false,
            };
            !p.nodes.iter().any(|l| l.kind == K::Let && l.c == n.c) || p.nodes.iter().any(shows)
        }
        _ => true,
    }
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
    let fits = |r: i128, what: &str| {
        let v = mask(t, r as u64);
        if wide(ty, v) == r { Ok(v as u128) } else { Err(("constant-overflow", at, format!("{what} overflows `{}`", crate::item::prim_name(t)))) }
    };
    Ok(match n.kind {
        K::Lit => {
            let v = p.lit_value(n);
            if is_128_ty(t) { v } else { mask(t, v as u64) as u128 }
        }
        K::Number if n.op == 0 => (n.a as u64 | (n.b as u64) << 32) as u128,
        K::Float | K::Const => p.lit_value(n),
        K::Bool | K::Char => n.a as u128,
        K::Not => {
            let v = !eval128(p, c, n.a)?;
            if is_128_ty(t) { v } else { mask(t, v as u64) as u128 }
        }
        K::Neg => {
            let v = eval128(p, c, n.a)?;
            if t == F64 { return Ok((v as u64 ^ 1 << 63) as u128) }
            if t == F32 { return Ok((v as u64 ^ 1 << 31) as u128) }
            if t == I128 {
                if p.nodes[n.a as usize].kind == K::Lit { return Ok(v.wrapping_neg()) }
                return (v as i128).checked_neg().map(|r| r as u128).ok_or_else(|| ("constant-overflow", at, "this negation overflows `i128`".into()));
            }
            // For a literal, the sign belongs to the number.
            if p.nodes[n.a as usize].kind == K::Lit { mask(t, (v as u64).wrapping_neg()) as u128 } else { fits(-wide(ty, v as u64), "this negation")? }
        }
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
            let Tree::Parts(way, _) = &*tree(p, c, n.a)? else { return Err(("unsupported", at, "this is not supported in constants".into())) };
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
            _ => return Err(("unsupported", at, "this is not supported in constants".into())),
        },
        _ => return Err(("unsupported", at, "this is not supported in constants".into())),
    })
}

/// Evaluate a part that Rust evaluates only if `runs`. rustc has checks of its
/// own for the other parts, which differ between kinds of constants.
fn part(p: &Parser, c: Typed, id: u32, runs: bool) -> Result<u128, Bad> {
    eval128(p, c, id).map_err(|bad| never_runs(bad, runs))
}
fn never_runs(bad: Bad, runs: bool) -> Bad { if runs { bad } else { ("unsupported", bad.1, format!("{}, in a part that never runs; leave it out", bad.2)) } }

/// The operation at `id`, given its left operand.
fn binary(p: &Parser, c: Typed, id: u32, l: u128) -> Result<u128, Bad> {
    let n = p.nodes[id as usize];
    let t = c.ty(n.a);
    if t >= STRUCT { return Err(("unsupported", (n.start, n.end), "this is not supported in constants".into())) }
    let r = eval128(p, c, n.b)?;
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
            0 => if signed { (l as i128).checked_add(r as i128).ok_or_else(ov)? as u128 } else { l.checked_add(r).ok_or_else(ov)? },
            1 => if signed { (l as i128).checked_sub(r as i128).ok_or_else(ov)? as u128 } else { l.checked_sub(r).ok_or_else(ov)? },
            2 => if signed { (l as i128).checked_mul(r as i128).ok_or_else(ov)? as u128 } else { l.checked_mul(r).ok_or_else(ov)? },
            3 | 4 if r == 0 => return bad("this divides by zero".into()),
            3 => if signed { (l as i128).checked_div(r as i128).ok_or_else(ov)? as u128 } else { l / r },
            4 => if signed { (l as i128).checked_rem(r as i128).ok_or_else(ov)? as u128 } else { l % r },
            5 => l & r,
            6 => l | r,
            7 => l ^ r,
            _ => {
                let bt = c.ty(n.b);
                let bad_shift = |v: i128| bad(format!("this shifts by {v}, but a `{}` has 128 bits", crate::item::prim_name(t)));
                let shift = if bt == I128 {
                    let s = r as i128;
                    if !(0..128).contains(&s) { return bad_shift(s) }
                    s as u32
                } else if bt == U128 {
                    if r >= 128 { return bad_shift(r as i128) }
                    r as u32
                } else {
                    let s = wide(scalar(bt), r as u64);
                    if !(0..128).contains(&s) { return bad_shift(s) }
                    s as u32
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
            let b = if bt == I128 { r as i128 } else if bt == U128 { r.min(u128::from(u32::MAX)) as i128 } else { wide(scalar(bt), r as u64) };
            if b < 0 || b >= ty.bits() as i128 { return bad(format!("this shifts by {b}, but a `{}` has {} bits", crate::item::prim_name(t), ty.bits())) }
            if n.op == 8 { return Ok(mask(t, (l as u64) << b) as u128) }
            a >> b
        }
    };
    let bits = mask(t, v as u64);
    if wide(ty, bits) == v { Ok(bits as u128) } else { bad(format!("this overflows `{}`", crate::item::prim_name(t))) }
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

fn cast128(from: Tv, to: Tv, v: u128) -> u128 {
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
