//! The values of constants and array lengths. Everything in an expression is
//! evaluated, also what would never run, so an error anywhere refuses it.
use crate::builtin as method;
use crate::check::{Checked, Checker, scalar};
use crate::parse::*;
use crate::types::*;
use crate::diag;
use pon_ir::{Diag, Ty};
use std::cmp::Ordering;

/// Code, place and message.
type Bad = (&'static str, (u32, u32), String);

/// The value of the constant expression `text`, which must have the type `ty`: its
/// bits, or for text an index into `Types::texts`. Diagnostics are relative to it.
pub fn value(tt: &mut Types, text: &str, ty: Tv, owner: &str) -> Result<u64, (Vec<Diag>, Trouble)> {
    let mut p = Parser::new(text, Some(owner).filter(|o| !o.is_empty()));
    let e = p.only_expr();
    if p.fatal { return Err((p.diags, Trouble::Blocked)) }
    let outer = std::mem::replace(&mut tt.blocked, false);
    let depth = p.nodes[e as usize].depth;
    let checked = tt.deeper(depth, |tt| {
        let mut c = Checker::new(&mut p, tt, UNIT, false);
        c.constant(e, ty);
        c.done()
    });
    let blocked = std::mem::replace(&mut tt.blocked, outer);
    let checked = checked.map_err(|t| (vec![], t))?;
    if let Some(at) = tt.cycle.take() { return Err((p.diags, Trouble::Cycle(at))) }
    if blocked || !p.diags.is_empty() { return Err((p.diags, Trouble::Blocked)) }
    if ty == REF_STR {
        let n = p.nodes[e as usize];
        if n.kind != K::Str { return Err((vec![diag("unsupported", n.start, n.end, "a text constant must be a literal or another constant".into())], Trouble::Blocked)) }
        tt.texts.push(std::mem::take(&mut p.strs[n.a as usize]));
        return Ok(tt.texts.len() as u64 - 1);
    }
    eval(&p, &checked, e).map_err(|(code, at, msg)| (vec![diag(code, at.0, at.1, msg)], Trouble::Blocked))
}

/// The length in an array type. Its place is lost, so an error is reported for the type.
pub fn length(tt: &mut Types, text: &str, owner: &str) -> Result<u64, Trouble> {
    value(tt, text, USIZE, owner).map_err(|(diags, t)| match diags.into_iter().next() {
        Some(d) => Trouble::Report(d.code, format!("in the length: {}", d.message), None),
        None => t,
    })
}

/// A constant of a primitive type, such as `i32::MAX`.
pub fn builtin(t: Tv, name: &[u8]) -> Option<u64> {
    if t == F64 {
        let v = match name {
            b"MAX" => f64::MAX, b"MIN" => f64::MIN, b"INFINITY" => f64::INFINITY, b"NEG_INFINITY" => f64::NEG_INFINITY,
            b"NAN" => f64::NAN, b"EPSILON" => f64::EPSILON, _ => return None,
        };
        return Some(v.to_bits());
    }
    if !is_int_ty(t) { return None }
    let (max, signed) = limit(t);
    match name { b"MAX" => Some(max), b"MIN" => Some(if signed { max + 1 } else { 0 }), _ => None }
}

/// The bits of `v` as a number of type `ty`.
pub fn wide(ty: Ty, v: u64) -> i128 {
    let up = 64 - ty.bits();
    if ty.is_signed() { ((v << up) as i64 >> up) as i128 } else { v as i128 }
}

/// Evaluate a checked expression.
pub fn eval(p: &Parser, c: &Checked, id: u32) -> Result<u64, Bad> {
    let n = p.nodes[id as usize];
    let at = (n.start, n.end);
    let t = c.ty(id);
    let ty = scalar(t);
    let fits = |r: i128, what: &str| {
        let v = mask(t, r as u64);
        if wide(ty, v) == r { Ok(v) } else { Err(("constant-overflow", at, format!("{what} overflows `{}`", crate::item::prim_name(t)))) }
    };
    Ok(match n.kind {
        K::Lit => {
            let v = n.a as u64 | (n.b as u64) << 32;
            // The checker has allowed for `-128`.
            mask(t, v)
        }
        K::Float | K::Const => n.a as u64 | (n.b as u64) << 32,
        K::Bool | K::Char => n.a as u64,
        K::Not => mask(t, !eval(p, c, n.a)?),
        K::Neg => {
            let v = eval(p, c, n.a)?;
            if t == F64 { return Ok(v ^ 1 << 63) }
            // For a literal, the sign belongs to the number.
            if p.nodes[n.a as usize].kind == K::Lit { mask(t, v.wrapping_neg()) } else { fits(-wide(ty, v), "this negation")? }
        }
        K::Bin => {
            // A long chain leans left, so walk that side in a loop.
            let mut spine = vec![];
            let mut left = id;
            while p.nodes[left as usize].kind == K::Bin { spine.push(left); left = p.nodes[left as usize].a }
            let mut v = eval(p, c, left)?;
            for m in spine.into_iter().rev() { v = binary(p, c, m, v)? }
            v
        }
        K::And => { let v = eval(p, c, n.a)?; v & part(p, c, n.b, v != 0)? }
        K::Or => { let v = eval(p, c, n.a)?; v | part(p, c, n.b, v == 0)? }
        K::Cast => cast(c.ty(n.a), t, eval(p, c, n.a)?),
        K::If if n.c != NONE => {
            let cond = eval(p, c, n.a)? != 0;
            let (yes, no) = (part(p, c, n.b, cond)?, part(p, c, n.c, !cond)?);
            if cond { yes } else { no }
        }
        K::Block if n.b == 0 && n.c != NONE => eval(p, c, n.c)?,
        K::Method if n.op < method::WRAPPING => {
            let (a, b) = (wide(ty, eval(p, c, n.a)?), wide(ty, eval(p, c, p.extra[n.b as usize])?));
            mask(t, match n.op { 0 => a.wrapping_add(b), 1 => a.wrapping_sub(b), _ => a.wrapping_mul(b) } as u64)
        }
        _ => return Err(("unsupported", at, "this is not supported in constants".into())),
    })
}

/// Evaluate a part that Rust evaluates only if `runs`. rustc has checks of its
/// own for the other parts, which differ between kinds of constants.
fn part(p: &Parser, c: &Checked, id: u32, runs: bool) -> Result<u64, Bad> {
    eval(p, c, id).map_err(|bad| if runs { bad } else { ("unsupported", bad.1, format!("{}, in a part that never runs; leave it out", bad.2)) })
}

/// The operation at `id`, given its left operand.
fn binary(p: &Parser, c: &Checked, id: u32, l: u64) -> Result<u64, Bad> {
    let n = p.nodes[id as usize];
    let t = c.ty(n.a);
    if t >= STRUCT { return Err(("unsupported", (n.start, n.end), "this is not supported in constants".into())) }
    let r = eval(p, c, n.b)?;
    let ty = scalar(t);
    let bad = |m: String| Err(("constant-overflow", (n.start, n.end), m));
    if t == F64 {
        let (a, b) = (f64::from_bits(l), f64::from_bits(r));
        if n.op >= CMP { return Ok(holds(n.op, a.partial_cmp(&b))) }
        return Ok(match n.op { 0 => a + b, 1 => a - b, 2 => a * b, 3 => a / b, _ => a % b }.to_bits());
    }
    let (a, b) = (wide(ty, l), wide(ty, r));
    if n.op >= CMP { return Ok(holds(n.op, Some(a.cmp(&b)))) }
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
        5 => return Ok(l & r),
        6 => return Ok(l | r),
        7 => return Ok(l ^ r),
        _ => {
            let b = wide(scalar(c.ty(n.b)), r);
            if b < 0 || b >= ty.bits() as i128 { return bad(format!("this shifts by {b}, but a `{}` has {} bits", crate::item::prim_name(t), ty.bits())) }
            if n.op == 8 { return Ok(mask(t, l << b)) }
            a >> b
        }
    };
    let bits = mask(t, v as u64);
    if wide(ty, bits) == v { Ok(bits) } else { bad(format!("this overflows `{}`", crate::item::prim_name(t))) }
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

fn cast(from: Tv, to: Tv, v: u64) -> u64 {
    let (f, t) = (scalar(from), scalar(to));
    match (f, t) {
        (Ty::F64, Ty::F64) => v,
        (Ty::F64, _) => {
            // Saturates, and turns NaN into 0, as `as` does.
            let (max, signed) = limit(to);
            let x = f64::from_bits(v) as i128;
            mask(to, x.clamp(if signed { -(max as i128) - 1 } else { 0 }, max as i128) as u64)
        }
        (_, Ty::F64) => (if f.is_signed() { wide(f, v) as i64 as f64 } else { v as f64 }).to_bits(),
        _ => mask(to, wide(f, v) as u64),
    }
}
