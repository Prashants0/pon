//! What the library methods and the print macros do, on the values of the interpreter.
use crate::ast::*;
use crate::interp::{Flow, R, Val, bad, type_of};
use std::cmp::Ordering;

/// Methods that change their receiver.
pub const CHANGES: [&str; 22] = [
    "push", "push_str", "+=", "clear", "truncate", "insert", "insert_str", "resize", "remove", "swap_remove", "append", "extend_from_slice", "swap", "reverse", "sort", "sort_unstable", "fill",
    "copy_from_slice", "retain", "dedup", "pop", "take",
];
/// Longer values than this are a mistake of an edit, not a program worth running.
const LIMIT: usize = 100_000;

pub fn text(v: &Val) -> Option<&str> {
    match v {
        Val::T(s) | Val::Str(s) => Some(s),
        _ => None,
    }
}
pub fn list(v: &Val) -> Option<(Ty, &Vec<Val>)> {
    match v {
        Val::A(t, x) | Val::V(t, x) => Some((*t, x)),
        _ => None,
    }
}
fn list_mut(v: &mut Val) -> Option<&mut Vec<Val>> {
    match v {
        Val::A(_, x) | Val::V(_, x) => Some(x),
        _ => None,
    }
}
fn number(v: Option<&Val>) -> Result<usize, Flow> {
    match v {
        Some(Val::I(Ty::Usize, n)) => Ok(*n as usize),
        _ => bad("wanted a usize"),
    }
}
fn small(v: Option<&Val>) -> Result<usize, Flow> {
    let n = number(v)?;
    if n > LIMIT { Err(Flow::Fuel) } else { Ok(n) }
}
fn stop<T>(why: &'static str) -> Result<T, Flow> {
    Err(Flow::Panic(why))
}

pub fn compare(a: &Val, b: &Val) -> Option<Ordering> {
    Some(match (a, b) {
        (Val::I(Ty::U128, a), Val::I(Ty::U128, b)) => (*a as u128).cmp(&(*b as u128)),
        (Val::I(t, a), Val::I(u, b)) if t == u => a.cmp(b),
        (Val::B(a), Val::B(b)) => a.cmp(b),
        (Val::C(a), Val::C(b)) => a.cmp(b),
        (a, b) => text(a)?.cmp(text(b)?),
    })
}

/// Cut `lo..hi` out of a value, for reading.
pub fn part(v: &Val, lo: Option<usize>, hi: Option<usize>) -> R {
    if let Some(s) = text(v) {
        let (lo, hi) = range(s.len(), lo, hi)?;
        return match s.get(lo..hi) {
            Some(s) => Ok(Val::T(s.into())),
            None => stop("boundary"),
        };
    }
    let Some((t, x)) = list(v) else { return bad("part of this") };
    let (lo, hi) = range(x.len(), lo, hi)?;
    Ok(Val::A(t, x[lo..hi].to_vec()))
}
pub fn range(len: usize, lo: Option<usize>, hi: Option<usize>) -> Result<(usize, usize), Flow> {
    let (lo, hi) = (lo.unwrap_or(0), hi.unwrap_or(len));
    if lo > hi || hi > len { stop("range") } else { Ok((lo, hi)) }
}

pub fn some(t: Ty, v: Option<Val>) -> Val {
    Val::E(option(t), if v.is_some() { SOME } else { NONE }, v.into_iter().collect())
}
/// `Ok` of the first type or `Err` of the second.
fn either(t: (Ty, Ty), v: Result<Val, Val>) -> Val {
    let (id, v) = match v {
        Ok(v) => (OK, v),
        Err(v) => (ERR, v),
    };
    Val::E(result(t.0, t.1), id, vec![v])
}
/// What `Default` makes.
fn default(t: Ty) -> Option<Val> {
    Some(match t {
        Ty::F64 => Val::F(0.0),
        Ty::F32 => Val::F32(0.0),
        Ty::Bool => Val::B(false),
        Ty::Unit => Val::U,
        Ty::Char => Val::C('\0'),
        Ty::Text => Val::T(String::new()),
        Ty::Str => Val::Str(String::new()),
        Ty::V(t) => Val::V(*t, vec![]),
        Ty::O(t) => some(*t, None),
        Ty::T(t) => Val::Tu(t.iter().map(|t| default(*t)).collect::<Option<_>>()?),
        t if t.is_int() => Val::I(t, 0),
        _ => return None,
    })
}

/// The methods of numbers with an answer for what does not fit.
fn integer(name: &str, t: Ty, x: i128, a: Option<&Val>) -> R {
    let bits = t.bits();
    let mask = !0u128 >> (128 - bits);
    let raw = (x as u128) & mask;
    match (name, a) {
        ("leading_zeros", None) => return Ok(Val::I(Ty::U32, (raw.leading_zeros() - (128 - bits)) as i128)),
        ("trailing_zeros", None) => return Ok(Val::I(Ty::U32, if raw == 0 { bits as i128 } else { raw.trailing_zeros() as i128 })),
        ("count_ones", None) => return Ok(Val::I(Ty::U32, raw.count_ones() as i128)),
        ("count_zeros", None) => return Ok(Val::I(Ty::U32, (bits - raw.count_ones()) as i128)),
        ("leading_ones", None) => return Ok(Val::I(Ty::U32, ((!raw & mask).leading_zeros() - (128 - bits)) as i128)),
        ("trailing_ones", None) => {
            let inv = !raw & mask;
            return Ok(Val::I(Ty::U32, if inv == 0 { bits as i128 } else { inv.trailing_zeros() as i128 }));
        }
        ("swap_bytes", None) => {
            let v = match bits {
                8 => raw,
                16 => (raw as u16).swap_bytes() as u128,
                32 => (raw as u32).swap_bytes() as u128,
                64 => (raw as u64).swap_bytes() as u128,
                _ => raw.swap_bytes(),
            };
            return Ok(Val::I(t, t.wrap(v as i128)));
        }
        ("reverse_bits", None) => return Ok(Val::I(t, t.wrap((raw.reverse_bits() >> (128 - bits)) as i128))),
        ("rotate_left" | "rotate_right", Some(Val::I(Ty::U32, y))) => {
            let n = (*y as u32) & (bits - 1);
            let v = if n == 0 { raw } else if name == "rotate_left" { (raw << n) | (raw >> (bits - n)) } else { (raw >> n) | (raw << (bits - n)) };
            return Ok(Val::I(t, t.wrap((v & mask) as i128)));
        }
        _ => {}
    }
    let y = match (name, a) {
        ("abs", None) => 0,
        ("pow", Some(Val::I(Ty::U32, y))) => *y,
        (_, Some(Val::I(u, y))) if *u == t && name != "pow" => *y,
        _ => return bad(format!("integer.{name}")),
    };
    if t == Ty::U128 {
        let (a, b) = (x as u128, y as u128);
        return Ok(match name {
            "min" => Val::I(t, a.min(b) as i128),
            "max" => Val::I(t, a.max(b) as i128),
            "pow" => return a.checked_pow(y as u32).map_or(stop("overflow"), |v| Ok(Val::I(t, v as i128))),
            "rem_euclid" if b == 0 => return stop("divide by zero"),
            "rem_euclid" => Val::I(t, a.rem_euclid(b) as i128),
            "checked_add" => some(t, a.checked_add(b).map(|v| Val::I(t, v as i128))),
            "checked_sub" => some(t, a.checked_sub(b).map(|v| Val::I(t, v as i128))),
            "checked_mul" => some(t, a.checked_mul(b).map(|v| Val::I(t, v as i128))),
            "checked_div" => some(t, a.checked_div(b).map(|v| Val::I(t, v as i128))),
            "checked_rem" => some(t, a.checked_rem(b).map(|v| Val::I(t, v as i128))),
            "overflowing_add" => { let (v, o) = a.overflowing_add(b); Val::Tu(vec![Val::I(t, v as i128), Val::B(o)]) }
            "overflowing_sub" => { let (v, o) = a.overflowing_sub(b); Val::Tu(vec![Val::I(t, v as i128), Val::B(o)]) }
            "overflowing_mul" => { let (v, o) = a.overflowing_mul(b); Val::Tu(vec![Val::I(t, v as i128), Val::B(o)]) }
            "saturating_add" => Val::I(t, a.saturating_add(b) as i128),
            "saturating_sub" => Val::I(t, a.saturating_sub(b) as i128),
            "saturating_mul" => Val::I(t, a.saturating_mul(b) as i128),
            _ => return bad(format!("integer.{name}")),
        });
    }
    let fits = |v: i128| v >= t.min() && v <= t.max();
    let (value, low) = match name.rsplit('_').next().unwrap() {
        "add" => (x.checked_add(y), x.wrapping_add(y)),
        "sub" => (x.checked_sub(y), x.wrapping_sub(y)),
        "mul" => (x.checked_mul(y), x.wrapping_mul(y)),
        "div" | "rem" | "euclid" if y == 0 => (None, 0),
        "div" | "rem" | "euclid" if x == t.min() && y == -1 && t.signed() => (None, 0),
        "div" => (Some(x / y), 0),
        "rem" => (Some(x % y), 0),
        _ => (None, 0),
    };
    let sure = value.filter(|v| fits(*v));
    Ok(match name {
        "min" => Val::I(t, x.min(y)),
        "max" => Val::I(t, x.max(y)),
        "abs" => match x.checked_abs().filter(|v| fits(*v)) { Some(v) => Val::I(t, v), None => return stop("overflow") },
        "pow" => {
            let mut v = Some(1i128);
            for _ in 0..if x.unsigned_abs() < 2 { y.min(2 + y % 2) } else { y.min(130) } {
                v = v.and_then(|v| v.checked_mul(x)).filter(|v| fits(*v));
            }
            return v.map_or(stop("overflow"), |v| Ok(Val::I(t, v)));
        }
        "rem_euclid" if y == 0 => return stop("divide by zero"),
        "rem_euclid" if x == t.min() && y == -1 && t.signed() => return stop("divide overflow"),
        "rem_euclid" => Val::I(t, x.rem_euclid(y)),
        n if n.starts_with("checked_") => some(t, sure.map(|v| Val::I(t, v))),
        n if n.starts_with("overflowing_") => Val::Tu(vec![Val::I(t, t.wrap(low)), Val::B(sure.is_none())]),
        n if n.starts_with("saturating_") => {
            let far = value.unwrap_or(if name.ends_with("mul") { if (x < 0) != (y < 0) { i128::MIN } else { i128::MAX } } else if name.ends_with("sub") { if y < 0 { i128::MAX } else { i128::MIN } } else if y < 0 { i128::MIN } else { i128::MAX });
            Val::I(t, far.clamp(t.min(), t.max()))
        }
        _ => return bad(format!("integer.{name}")),
    })
}

/// `s.parse::<T>()`
fn parse(name: &str, s: &str) -> R {
    fn answer<T, E: std::fmt::Debug + std::fmt::Display>(t: Ty, k: u8, r: Result<T, E>, f: impl Fn(T) -> Val) -> R {
        Ok(either((t, Ty::Fail(k)), r.map(f).map_err(|e| Val::Fail(k, format!("{e:?}"), e.to_string()))))
    }
    macro_rules! integers {
        ($($t:ident $ty:ident),*) => {
            match name {
                $(concat!("parse::<", stringify!($t), ">") => answer(Ty::$ty, 0, s.parse::<$t>(), |v| Val::I(Ty::$ty, v as i128)),)*
                "parse::<f64>" => answer(Ty::F64, 1, s.parse(), Val::F),
                "parse::<f32>" => answer(Ty::F32, 1, s.parse(), Val::F32),
                "parse::<bool>" => answer(Ty::Bool, 2, s.parse(), Val::B),
                _ => bad(name),
            }
        };
    }
    integers!(i8 I8, u8 U8, i16 I16, u16 U16, i32 I32, u32 U32, i64 I64, u64 U64, i128 I128, u128 U128, isize Isize, usize Usize)
}

/// Methods of `Option` and `Result`.
fn choice(name: &str, ty: Ty, id: u32, x: &[Val], a: Option<&Val>) -> R {
    let same = |v: Option<&Val>| v.is_some_and(|v| type_of(v) == ty);
    let (t, e) = match ty {
        Ty::O(t) => (*t, None),
        Ty::Re(r) => (r.0, Some(r.1)),
        _ => return bad(format!("enum.{name}")),
    };
    let this = || Val::E(ty, id, x.to_vec());
    let good = matches!(id, SOME | OK);
    Ok(match (name, e) {
        ("is_some", None) | ("is_ok", Some(_)) => Val::B(good),
        ("is_none", None) | ("is_err", Some(_)) => Val::B(!good),
        ("unwrap" | "expect", _) if good => x[0].clone(),
        ("unwrap_err" | "expect_err", Some(_)) if !good => x[0].clone(),
        ("unwrap" | "unwrap_err", _) => return stop("unwrap"),
        ("expect" | "expect_err", _) => return stop("expect"),
        ("unwrap_or", _) if a.is_some_and(|a| type_of(a) == t) => if good { x[0].clone() } else { a.unwrap().clone() },
        ("unwrap_or_default", _) => match default(t) {
            Some(v) => if good { x[0].clone() } else { v },
            None => return bad("no Default"),
        },
        ("ok_or", None) => match a {
            Some(a) => either((t, type_of(a)), if good { Ok(x[0].clone()) } else { Err(a.clone()) }),
            None => return bad("ok_or"),
        },
        ("ok", Some(_)) => some(t, good.then(|| x[0].clone())),
        ("err", Some(e)) => some(e, (!good).then(|| x[0].clone())),
        ("or", None) if same(a) => if good { this() } else { a.unwrap().clone() },
        ("xor", None) if same(a) => match (good, matches!(a, Some(Val::E(_, SOME, _)))) {
            (true, false) => this(),
            (false, true) => a.unwrap().clone(),
            _ => some(t, None),
        },
        ("and", None) => match a {
            Some(Val::E(Ty::O(u), ..)) => if good { a.unwrap().clone() } else { some(**u, None) },
            _ => return bad("and"),
        },
        ("as_ref" | "copied" | "cloned", None) => this(),
        ("as_deref", None) if t == Ty::Str => some(Ty::Text, x.first().and_then(text).map(|s| Val::T(s.into()))),
        _ => return bad(format!("Option.{name}")),
    })
}

/// A method that only looks at its receiver.
pub fn ask(name: &str, v: &Val, args: &[Val]) -> R {
    let count = |n: usize| Ok(Val::I(Ty::Usize, n as i128));
    let a = args.first();
    if let ("to_string", Val::I(..) | Val::F(_) | Val::F32(_) | Val::B(_) | Val::C(_)) = (name, v) {
        let mut s = String::new();
        return if show(&Prog::empty(), v, Fmt::default(), &mut s) { Ok(Val::Str(s)) } else { bad("to_string") };
    }
    match v {
        Val::I(t, x) => return integer(name, *t, *x, a),
        Val::E(t, id, x) => return choice(name, *t, *id, x, a),
        Val::Fail(.., s) if name == "to_string" => return Ok(Val::Str(s.clone())),
        _ => {}
    }
    if let Val::C(c) = v {
        return Ok(match name {
            "to_digit" => match a {
                Some(Val::I(Ty::U32, n)) if (2..=36).contains(n) => some(Ty::U32, c.to_digit(*n as u32).map(|n| Val::I(Ty::U32, n as i128))),
                _ => return bad("to_digit"),
            },
            "len_utf8" => return count(c.len_utf8()),
            "to_ascii_uppercase" => Val::C(c.to_ascii_uppercase()),
            "to_ascii_lowercase" => Val::C(c.to_ascii_lowercase()),
            _ => Val::B(match name {
                "is_whitespace" => c.is_whitespace(),
                "is_ascii_digit" => c.is_ascii_digit(),
                "is_ascii_alphabetic" => c.is_ascii_alphabetic(),
                "is_ascii_alphanumeric" => c.is_ascii_alphanumeric(),
                "is_ascii_uppercase" => c.is_ascii_uppercase(),
                "is_ascii_lowercase" => c.is_ascii_lowercase(),
                "is_ascii_punctuation" => c.is_ascii_punctuation(),
                "is_ascii_whitespace" => c.is_ascii_whitespace(),
                _ => return bad(format!("char.{name}")),
            }),
        });
    }
    if let Some(s) = text(v) {
        let own = |s: String| if s.len() > LIMIT { Err(Flow::Fuel) } else { Ok(Val::Str(s)) };
        let cut = |s: &str| Ok(Val::T(s.into()));
        // A pattern is text or a character.
        let find = |f: &dyn Fn(&str) -> bool| match a {
            Some(Val::C(c)) => Ok(Val::B(f(c.encode_utf8(&mut [0; 4])))),
            Some(p) if text(p).is_some() => Ok(Val::B(f(text(p).unwrap()))),
            _ => bad("pattern"),
        };
        // Where it stands, and how long it is.
        let place = |last: bool| match a {
            Some(Val::C(c)) => Ok((if last { s.rfind(*c) } else { s.find(*c) }, c.len_utf8())),
            Some(p) if text(p).is_some() => Ok((if last { s.rfind(text(p).unwrap()) } else { s.find(text(p).unwrap()) }, text(p).unwrap().len())),
            _ => bad("pattern"),
        };
        let count = |n: usize| Val::I(Ty::Usize, n as i128);
        let one = |c: Option<char>| Ok(some(Ty::Char, c.map(Val::C)));
        return match name {
            _ if name.starts_with("parse::") => parse(name, s),
            "find" | "rfind" => Ok(some(Ty::Usize, place(name == "rfind")?.0.map(count))),
            "split_once" | "rsplit_once" => {
                let (i, n) = place(name == "rsplit_once")?;
                Ok(some(tuple(vec![Ty::Text; 2]), i.map(|i| Val::Tu(vec![Val::T(s[..i].into()), Val::T(s[i + n..].into())]))))
            }
            "strip_prefix" => Ok(some(Ty::Text, matches!(find(&|p| s.starts_with(p))?, Val::B(true)).then(|| Val::T(s[place(false).unwrap().1..].into())))),
            "strip_suffix" => Ok(some(Ty::Text, matches!(find(&|p| s.ends_with(p))?, Val::B(true)).then(|| Val::T(s[..s.len() - place(false).unwrap().1].into())))),
            "chars().next" => one(s.chars().next()),
            "chars().last" => one(s.chars().last()),
            "chars().nth" => one(s.chars().nth(number(a)?)),
            "is_empty" => Ok(Val::B(s.is_empty())),
            "as_str" => cut(s),
            "trim" => cut(s.trim()),
            "trim_start" => cut(s.trim_start()),
            "trim_end" => cut(s.trim_end()),
            "as_bytes" => Ok(Val::A(Ty::U8, s.bytes().map(|b| Val::I(Ty::U8, b as i128)).collect())),
            "to_string" | "to_owned" => own(s.into()),
            "to_ascii_uppercase" => own(s.to_ascii_uppercase()),
            "to_ascii_lowercase" => own(s.to_ascii_lowercase()),
            "contains" => find(&|p| s.contains(p)),
            "starts_with" => find(&|p| s.starts_with(p)),
            "ends_with" => find(&|p| s.ends_with(p)),
            "repeat" => {
                let n = small(a)?;
                if s.len() * n > LIMIT { Err(Flow::Fuel) } else { own(s.repeat(n)) }
            }
            "replace" => match (a, args.get(1).and_then(text)) {
                (Some(Val::C(c)), Some(to)) => own(s.replace(*c, to)),
                (Some(p), Some(to)) if text(p).is_some() => own(s.replace(text(p).unwrap(), to)),
                _ => bad("replace"),
            },
            _ => bad(format!("text.{name}")),
        };
    }
    let Some((t, x)) = list(v) else { return bad(format!("method {name}")) };
    let other = a.and_then(list).filter(|o| o.0 == t).map(|o| o.1);
    match name {
        "is_empty" => Ok(Val::B(x.is_empty())),
        "first" => Ok(some(t, x.first().cloned())),
        "last" => Ok(some(t, x.last().cloned())),
        "get" => Ok(some(t, x.get(number(a)?).cloned())),
        "binary_search" if a.is_some_and(|a| compare(a, a).is_some() && type_of(a) == t) => {
            let count = |n| Val::I(Ty::Usize, n as i128);
            Ok(either((Ty::Usize, Ty::Usize), x.binary_search_by(|v| compare(v, a.unwrap()).unwrap()).map(count).map_err(count)))
        }
        "as_slice" => Ok(Val::A(t, x.clone())),
        "to_vec" => Ok(Val::V(t, x.clone())),
        "contains" => match a {
            Some(a) if type_of(a) == t => Ok(Val::B(x.contains(a))),
            _ => bad("contains"),
        },
        "starts_with" => other.map_or(bad("starts_with"), |o| Ok(Val::B(x.starts_with(o)))),
        "ends_with" => other.map_or(bad("ends_with"), |o| Ok(Val::B(x.ends_with(o)))),
        "concat" | "join" if t.textual() => {
            let v: Vec<&str> = x.iter().filter_map(text).collect();
            let between = if name == "concat" { Some("") } else { a.and_then(text) };
            between.map_or(bad("join"), |b| Ok(Val::Str(v.join(b))))
        }
        _ => bad(format!("vector.{name}")),
    }
}

/// A method that changes the value at `v`, or the elements `cut` of it.
pub fn change(name: &str, v: &mut Val, cut: Option<(usize, usize)>, args: Vec<Val>) -> R {
    let mut args = args.into_iter();
    let a = args.next();
    if let Val::Str(s) = v {
        let inside = |s: &str, i: usize| s.is_char_boundary(i);
        match (name, &a, args.next()) {
            ("push", Some(Val::C(c)), _) => s.push(*c),
            ("push_str" | "+=", Some(t), _) if text(t).is_some() => s.push_str(text(t).unwrap()),
            ("clear", None, _) => s.clear(),
            ("truncate", n, _) => {
                let n = number(n.as_ref())?;
                if n < s.len() && !inside(s, n) {
                    return stop("boundary");
                }
                s.truncate(n)
            }
            ("insert", n, Some(Val::C(c))) => {
                let n = number(n.as_ref())?;
                if !inside(s, n) {
                    return stop("boundary");
                }
                s.insert(n, c)
            }
            ("insert_str", n, Some(t)) if text(&t).is_some() => {
                let n = number(n.as_ref())?;
                if !inside(s, n) {
                    return stop("boundary");
                }
                s.insert_str(n, text(&t).unwrap())
            }
            _ => return bad(format!("String.{name}")),
        }
        return if s.len() > LIMIT { Err(Flow::Fuel) } else { Ok(Val::U) };
    }
    if let Val::E(Ty::O(t), id, x) = v {
        let new = match (name, a) {
            ("take", None) => None,
            ("replace" | "insert", Some(a)) if type_of(&a) == **t => Some(a),
            _ => return bad(format!("Option.{name}")),
        };
        let old = std::mem::replace(x, new.into_iter().collect());
        let old = some(**t, old.into_iter().next());
        *id = if x.is_empty() { NONE } else { SOME };
        return Ok(if name == "insert" { Val::U } else { old });
    }
    let Some((t, _)) = list(v) else { return bad(format!("change by {name}")) };
    let grows = matches!(v, Val::V(..)) && cut.is_none();
    let x = list_mut(v).unwrap();
    if !grows || matches!(name, "swap" | "reverse" | "sort" | "sort_unstable" | "fill" | "copy_from_slice") {
        let (lo, hi) = cut.unwrap_or((0, x.len()));
        let x = &mut x[lo..hi];
        match (name, a) {
            ("swap", i) => {
                let (i, j) = (number(i.as_ref())?, number(args.next().as_ref())?);
                if i >= x.len() || j >= x.len() {
                    return stop("index");
                }
                x.swap(i, j)
            }
            ("reverse", None) => x.reverse(),
            ("sort" | "sort_unstable", None) => {
                if x.iter().any(|v| compare(v, v).is_none()) {
                    return bad("sort");
                }
                x.sort_by(|a, b| compare(a, b).unwrap())
            }
            ("fill", Some(v)) if type_of(&v) == t => x.fill(v),
            ("copy_from_slice", Some(o)) => match list(&o) {
                Some((u, o)) if u == t => {
                    if o.len() != x.len() {
                        return stop("length");
                    }
                    x.clone_from_slice(o)
                }
                _ => return bad("copy_from_slice"),
            },
            _ => return bad(format!("slice.{name}")),
        }
        return Ok(Val::U);
    }
    let fits = |v: &Option<Val>| v.as_ref().is_some_and(|v| type_of(v) == t);
    match name {
        "push" if fits(&a) => x.extend(a),
        "clear" if a.is_none() => x.clear(),
        "pop" if a.is_none() => return Ok(some(t, x.pop())),
        "truncate" => x.truncate(number(a.as_ref())?),
        "resize" => {
            let (n, v) = (small(a.as_ref())?, args.next());
            if !fits(&v) {
                return bad("resize");
            }
            x.resize(n, v.unwrap())
        }
        "insert" => {
            let (n, v) = (number(a.as_ref())?, args.next());
            if !fits(&v) {
                return bad("insert");
            }
            if n > x.len() {
                return stop("insert");
            }
            x.insert(n, v.unwrap())
        }
        "remove" | "swap_remove" => {
            let n = number(a.as_ref())?;
            if n >= x.len() {
                return stop("remove");
            }
            return Ok(if name == "remove" { x.remove(n) } else { x.swap_remove(n) });
        }
        "append" | "extend_from_slice" => match a.as_ref().and_then(list) {
            Some((u, o)) if u == t => x.extend_from_slice(o),
            _ => return bad("append"),
        },
        _ => return bad(format!("Vec.{name}")),
    }
    if x.len() > LIMIT { Err(Flow::Fuel) } else { Ok(Val::U) }
}

/// Add to `out` what Rust prints. False if it would not compile.
pub fn show(p: &Prog, v: &Val, f: Fmt, out: &mut String) -> bool {
    let debug = f.kind == Conv::Debug;
    let all = |out: &mut String, open: &str, items: &[Val], close: &str| {
        out.push_str(open);
        for (i, v) in items.iter().enumerate() {
            out.push_str(if i > 0 { ", " } else { "" });
            if !show(p, v, f, out) {
                return false;
            }
        }
        out.push_str(close);
        true
    };
    if f.alt && debug {
        return false;
    }
    match v {
        Val::I(t, x) => {
            let (minus, start, digits) = match f.kind {
                Conv::Radix(c) => {
                    let bits = if t.bits() == 128 { *x as u128 } else { (*x as u128) & ((1u128 << t.bits()) - 1) };
                    match c {
                        'x' => (false, "0x", format!("{bits:x}")),
                        'X' => (false, "0x", format!("{bits:X}")),
                        'b' => (false, "0b", format!("{bits:b}")),
                        _ => (false, "0o", format!("{bits:o}")),
                    }
                }
                _ if *t == Ty::U128 => (false, "", (*x as u128).to_string()),
                _ => (*x < 0, "", x.unsigned_abs().to_string()),
            };
            let start = if f.alt { start } else { "" };
            signed(f, minus, start, &digits, out);
        }
        Val::F(x) if !matches!(f.kind, Conv::Radix(_)) => {
            let a = x.abs();
            let digits = match (f.digits, debug) {
                (Some(n), _) => format!("{a:.*}", n as usize),
                (_, true) => format!("{a:?}"),
                _ => format!("{a}"),
            };
            signed(Fmt { plus: f.plus && !x.is_nan(), ..f }, x.is_sign_negative() && !x.is_nan(), "", &digits, out);
        }
        Val::F32(x) if !matches!(f.kind, Conv::Radix(_)) => {
            let a = x.abs();
            let digits = match (f.digits, debug) {
                (Some(n), _) => format!("{a:.*}", n as usize),
                (_, true) => format!("{a:?}"),
                _ => format!("{a}"),
            };
            signed(Fmt { plus: f.plus && !x.is_nan(), ..f }, x.is_sign_negative() && !x.is_nan(), "", &digits, out);
        }
        Val::B(b) if !matches!(f.kind, Conv::Radix(_)) => padded(f, &b.to_string(), out),
        Val::C(c) if f.kind == Conv::Plain => padded(f, &c.to_string(), out),
        Val::T(s) | Val::Str(s) if f.kind == Conv::Plain => padded(f, s, out),
        // Quoted text knows no width.
        Val::C(c) if debug => out.push_str(&format!("{c:?}")),
        Val::T(s) | Val::Str(s) if debug => out.push_str(&format!("{s:?}")),
        Val::U if debug => padded(f, "()", out),
        Val::A(_, x) | Val::V(_, x) if debug => return all(out, "[", x, "]"),
        Val::Fail(_, d, s) => out.push_str(if debug { d } else { s }),
        Val::Tu(x) if debug => return all(out, "(", x, if x.len() == 1 { ",)" } else { ")" }),
        Val::E(Ty::O(_) | Ty::Re(_), id, x) if debug => {
            let (name, close) = [("None", ""), ("Some(", ")"), ("Ok(", ")"), ("Err(", ")")][(NONE - id) as usize];
            return all(out, name, x, close);
        }
        Val::S(s, x) | Val::E(Ty::S(s), _, x) if debug => {
            let Some(s) = p.get(*s).filter(|s| s.derives.debug) else { return false };
            let (name, shape, fields) = match v {
                Val::E(_, id, _) => match s.variants.iter().find(|v| v.id == *id) {
                    Some(v) => (&v.name, v.shape, &v.fields),
                    None => return false,
                },
                _ => (&s.name, Shape::Named, &s.fields),
            };
            out.push_str(name);
            if shape == Shape::Tuple && !x.is_empty() {
                return all(out, "(", x, ")");
            }
            for (i, (f1, v)) in fields.iter().zip(x).enumerate() {
                out.push_str(if i > 0 { ", " } else { " { " });
                out.push_str(&f1.name);
                out.push_str(": ");
                if !show(p, v, f, out) {
                    return false;
                }
            }
            out.push_str(if x.is_empty() { "" } else { " }" });
        }
        _ => return false,
    }
    true
}

/// Numbers: the sign comes first, `0` fills behind it, and they stand on the right.
fn signed(f: Fmt, minus: bool, start: &str, digits: &str, out: &mut String) {
    let head = format!("{}{start}", if minus { "-" } else if f.plus { "+" } else { "" });
    if f.zero {
        let n = (f.width.unwrap_or(0) as usize).saturating_sub(head.len() + digits.len());
        *out += &format!("{head}{}{digits}", "0".repeat(n));
    } else {
        fill(f, '>', &(head + digits), out);
    }
}
/// Text: cut to the precision, on the left.
fn padded(f: Fmt, s: &str, out: &mut String) {
    let s: String = s.chars().take(f.digits.map_or(usize::MAX, |n| n as usize)).collect();
    fill(f, '<', &s, out);
}
fn fill(f: Fmt, side: char, s: &str, out: &mut String) {
    let n = (f.width.unwrap_or(0) as usize).saturating_sub(s.chars().count());
    let before = match f.align.unwrap_or(side) {
        '<' => 0,
        '^' => n / 2,
        _ => n,
    };
    let c = f.fill.filter(|_| f.align.is_some()).unwrap_or(' ');
    out.extend(std::iter::repeat_n(c, before));
    out.push_str(s);
    out.extend(std::iter::repeat_n(c, n - before));
}
