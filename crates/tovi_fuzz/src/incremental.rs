//! `incremental`: edit a file again and again. After every edit the background process
//! must give exactly what a build from nothing gives.
use crate::ast::*;
use crate::fuzz::case_seed;
use crate::gen_ as generate;
use crate::infer::{self, Decls};
use crate::interp::{self, End};
use crate::shrink::{plain_value, remove_field, remove_part, remove_variant};
use crate::util::*;
use crate::trees::Tree;
use std::path::Path;
use std::sync::Mutex;

pub struct Options {
    pub seed: u64,
    pub cases: usize,
    pub jobs: usize,
    pub edits: usize,
    pub functions: usize,
    pub stop_after: usize,
}

/// Lines that make a function invalid without upsetting its neighbours (or, for the
/// last few, the whole file).
const POISON: [&str; 40] = [
    "let zz: i32 = true;",
    "let zz = nope + 1;",
    "nope(1);",
    "let zz: u32 = 4294967296;",
    "let zz = 1; zz = 2;",
    "let zz: i32; println!(\"{}\", zz);",
    "break;",
    "return 1u32 + 1u64;",
    "let zz = 1 as bool;",
    "let zz = 1.5 + 1;",
    "let zz = Nope { x: 1 };",
    "let zz = [1, 2]; zz.x;",
    "let zz = [1, true];",
    "let zz: [i32; 2] = [1; 3];",
    "let zz = NOPE;",
    "let zz = 300u8;",
    "for zz in 0..true { }",
    "let zz = String::new(); let yy = zz; println!(\"{}\", zz);",
    "let zz = vec![1]; let yy = zz; zz.len();",
    "let zz: String = \"a\";",
    "let zz: &str = 'a';",
    "let zz = vec![1, \"a\"];",
    "let zz = vec![1]; zz.push(2);",
    "let mut zz = vec![1]; for yy in &zz { zz.push(*yy); }",
    "let zz = vec![String::new()]; let yy = zz[0];",
    "let zz: Vec<i64> = vec![1i32];",
    "println!(\"{} {}\", 1);",
    "println!(\"{:x}\", \"a\");",
    "let zz = \"a\" + \"b\";",
    "match 5 { 1 => {} }",
    "let Some(zz) = None::<i32>;",
    "let zz: Option<i32> = 5;",
    "let zz = Some(1) + 1;",
    "let zz = Nope::A;",
    "if let Some(zz) = 5 { }",
    "let zz = Some(String::new()); let yy = zz; println!(\"{:?}\", zz);",
    "let (zz, yy) = (1, 2, 3);",
    "let zz = match 1 { 1 => 2, _ => \"a\" };",
    "let = ;",
    "{",
];

fn is_test(f: &Func) -> bool {
    f.head.starts_with("#[test]")
}
fn plain(p: &Prog) -> usize {
    p.fns.iter().filter(|f| !is_test(f)).count()
}

/// Literals may need a suffix after a call or a type around them changed.
fn settle(p: &mut Prog) {
    let d = Decls::new(p, &p.fns);
    for f in &mut p.fns {
        infer::settle(&f.params, f.ret, &mut f.body, &d);
    }
    infer::settle(&[], Ty::Unit, &mut p.mains[0], &d);
}

fn new_body(r: &mut Rng, p: &mut Prog, i: usize) {
    let f = p.fns[i].clone();
    let group = if f.rec { vec![f.clone()] } else { vec![] };
    let size = [15, 40, 80][r.below(3)];
    p.fns[i].body = generate::body(r, p, &f, i, &group, size);
}

fn calls(p: &mut Prog, id: u32, f: &mut dyn FnMut(&mut Expr)) {
    p.walk_up(&mut |e| {
        if matches!(e, Expr::Call(n, _) if *n == id) {
            f(e)
        }
    });
}

/// A name for a function where `like` stands. Few names, so that an old name soon comes back
/// with another meaning.
fn free_name(r: &mut Rng, p: &Prog, like: &Func) -> String {
    let home = like.owner.map(|o| o.0);
    if home.is_some() {
        return generate::fresh_name(r, &generate::METHODS, |n| p.fns.iter().any(|f| f.owner.map(|o| o.0) == home && f.name == n));
    }
    loop {
        let n = format!("f{}", r.below(p.fns.len() + 6));
        if p.fns.iter().all(|f| f.owner.is_some() || f.name != n) {
            return n;
        }
    }
}

fn literal_near(e: &mut Expr) {
    if let Expr::Lit { v, ty, .. } = e {
        *v = if *ty == Ty::F64 { (f64::from_bits(*v as u64) + 1.0).min(f64::MAX).to_bits() as u128 } else if *ty == Ty::F32 { (f32::from_bits(*v as u32) + 1.0).min(f32::MAX).to_bits() as u128 } else if *v < 100 { *v + 1 } else { *v - 1 };
    }
}

fn scalar(t: Ty) -> bool {
    t.is_int() || t.is_float()
}

/// A type for something new, often one that owns memory.
fn any(r: &mut Rng) -> Ty {
    let plain = [Ty::I32, Ty::U8, Ty::I64, Ty::Usize, Ty::F32, Ty::F64, Ty::Bool, Ty::Char, Ty::Text, Ty::Str];
    let e = *r.pick(&plain);
    if r.chance(35) { vec_of(if r.chance(20) { vec_of(e) } else { e }) } else if r.chance(20) { Ty::Str } else { e }
}
/// Another type that is close: other elements, or one more layer.
fn near(r: &mut Rng, t: Ty) -> Ty {
    match t {
        Ty::V(e) if r.chance(70) => vec_of(near(r, *e)),
        // Only the vector keeps a type that holds itself from being endless.
        Ty::V(e) => if e.named() { option(t) } else { *e },
        Ty::Text => Ty::Str,
        Ty::Str => *r.pick(&[Ty::Text, vec_of(Ty::Str), vec_of(Ty::U8)]),
        Ty::I32 => *r.pick(&[Ty::I64, Ty::U32, vec_of(Ty::I32)]),
        Ty::I64 => Ty::I32,
        Ty::O(t) => if r.chance(50) { *t } else { result(*t, Ty::Str) },
        Ty::Re(x) => if r.chance(50) { option(x.0) } else { result(x.0, near(r, x.1)) },
        Ty::T(t) => tuple(t.iter().copied().chain([Ty::I32]).collect()),
        t if r.chance(30) && generate::choices() => option(t),
        t if r.chance(30) => vec_of(t),
        _ => any(r),
    }
}
/// Structs that hold something that is not Copy may not claim to be. True if one lost that.
fn no_copy(p: &mut Prog) -> bool {
    let mut lost = false;
    for i in 0..p.structs.len() {
        if p.structs[i].derives.copy && !p.structs[i].all_fields().all(|f| p.copy(f.ty)) {
            p.structs[i].derives.copy = false;
            lost = true;
        }
    }
    lost
}

/// Added to the name of an edit after which something may need a derive or a borrow that went
/// away. Everything else is valid.
const UNSURE: &str = " (if it may)";
/// The same, but where rustc agrees Tovi may still refuse: it is not used then.
const STALE: &str = " alone (if it may)";

fn has_call(b: &Block, id: u32) -> bool {
    let mut found = false;
    b.clone().walk(&mut |e| found |= matches!(e, Expr::Call(n, _) if *n == id));
    found
}
/// Write everything again that calls this function: what it borrows has changed.
fn new_callers(r: &mut Rng, p: &mut Prog, id: u32) {
    for i in 0..p.fns.len() {
        if p.fns[i].id != id && has_call(&p.fns[i].body, id) {
            new_body(r, p, i);
        }
    }
    let f = p.fns.iter().find(|f| f.id == id).cloned();
    let mut main = std::mem::take(&mut p.mains[0].stmts);
    main.retain_mut(|s| {
        let one = Block { stmts: vec![s.clone()], tail: None };
        if has_call(&one, id) {
            let Some(f) = &f else { return false };
            *s = generate::call_stmt(r, p, f);
        }
        true
    });
    p.mains[0].stmts = main;
}

/// Write everything again that has a pattern like this, or a call to something like that in `main`.
fn redo(r: &mut Rng, p: &mut Prog, used: &dyn Fn(&Pat) -> bool) {
    let hit = |b: &Block| {
        let mut hit = false;
        b.clone().patterns(&mut |x| hit |= used(x));
        hit
    };
    for i in 0..p.fns.len() {
        if hit(&p.fns[i].body) {
            new_body(r, p, i);
        }
    }
    let mut main = std::mem::take(&mut p.mains[0].stmts);
    main.retain_mut(|s| {
        let mut one = Block { stmts: vec![s.clone()], tail: None };
        if hit(&one) {
            let mut id = None;
            one.walk(&mut |e| if let Expr::Call(n, _) = e { id = Some(*n) });
            let Some(f) = p.fns.iter().find(|f| Some(f.id) == id) else { return false };
            *s = generate::call_stmt(r, p, f);
        }
        true
    });
    p.mains[0].stmts = main;
}
/// Whether a pattern looks at this part, or is for this struct or variant.
fn about(id: u32) -> impl Fn(&Pat) -> bool {
    move |p| matches!(p, Pat::Parts(v, parts) if *v == id || parts.iter().any(|x| x.0 == id && x.1 != Pat::Wild))
}

/// Write the functions again that return a reference: to a field, perhaps, that is now a value without a
/// place. True if there are any.
fn returned(r: &mut Rng, p: &mut Prog) -> bool {
    let all: Vec<usize> = (0..p.fns.len()).filter(|&i| p.fns[i].ret.split().1 != Mode::Val).collect();
    all.iter().for_each(|&i| new_body(r, p, i));
    !all.is_empty()
}

/// Change what a function borrows or what its result refers to. Without `follow` nobody else
/// is changed, so that rustc may refuse them.
fn edit_borrows(r: &mut Rng, p: &mut Prog, i: usize, follow: bool) -> Option<String> {
    let mut f = p.fns[i].clone();
    let refs: Vec<usize> = (0..f.params.len()).filter(|&k| f.params[k].mode != Mode::Val).collect();
    let k = *r.pick(if refs.is_empty() { return None } else { &refs });
    let mut rewrite = true;
    let what = match (f.ret, r.weighted(&[5, 2, 2, 2])) {
        (Ty::R((_, mode)), 0) if refs.len() > 1 => {
            // Another lifetime for one of them. The result must still have come from somewhere.
            let x = &mut f.params[k];
            x.tied = !x.tied;
            if x.tied && mode.writes() && !x.mode.writes() || !f.params.iter().any(|x| x.tied) {
                return None;
            }
            // The text of nothing else changes, but who calls it has to be looked at again.
            rewrite = follow || r.chance(25);
            format!("lifetime of parameter {k} of")
        }
        (Ty::R((t, mode)), 1) => {
            let new = match mode {
                Mode::Mut => Mode::Ref,
                Mode::SliceMut => Mode::Slice,
                Mode::Ref if f.params.iter().all(|x| !x.tied || x.mode.writes()) => Mode::Mut,
                Mode::Slice if f.params.iter().all(|x| !x.tied || x.mode.writes()) => Mode::SliceMut,
                _ => return None,
            };
            f.ret = refer(*t, new);
            "`mut` in the result of".into()
        }
        (ret, 2) => {
            let old = ret.split();
            f.params.iter_mut().for_each(|x| x.tied = false);
            f.ret = if old.1 == Mode::Val { generate::borrowed(r, p, &mut f.params)? } else if old.1.slice() { vec_of(old.0) } else { old.0 };
            "borrow or value as result of".into()
        }
        (ret, _) => {
            let x = &mut f.params[k];
            let new = match x.mode {
                Mode::Ref => Mode::Mut,
                Mode::Mut if !(x.tied && ret.split().1.writes()) => Mode::Ref,
                Mode::Slice => Mode::SliceMut,
                Mode::SliceMut if !(x.tied && ret.split().1.writes()) => Mode::Slice,
                _ => return None,
            };
            x.mode = new;
            if !follow {
                calls(p, f.id, &mut |e| {
                    if let Expr::Call(_, a) = e && let Some(Expr::Ref(m, _)) = a.get_mut(k) {
                        *m = new.writes();
                    }
                });
            }
            format!("`mut` of parameter {k} of")
        }
    };
    let (id, name) = (f.id, f.name.clone());
    if !p.callable(&f.params, f.ret) {
        return None;
    }
    p.fns[i] = f;
    // Their results are written down, and rustc does not look at them here.
    p.fns.retain(|f| !is_test(f) || !has_call(&f.body, id));
    if rewrite {
        new_body(r, p, i);
    }
    if follow {
        new_callers(r, p, id);
    }
    Some(format!("change {what} {name}{}", if follow { "" } else { STALE }))
}

/// Apply one edit and say what it was.
fn edit(r: &mut Rng, p: &mut Prog) -> String {
    if r.chance(40) && !p.structs.is_empty() {
        return edit_declaration(r, p);
    }
    let n = plain(p);
    let i = r.below(n);
    let (id, name) = (p.fns[i].id, p.fns[i].name.clone());
    let other = |r: &mut Rng, t: Ty| loop {
        let u = *r.pick(&INTS);
        if u != t {
            return u;
        }
    };
    // Parameters that may come and go.
    let fixed = p.fns[i].method() as usize + p.fns[i].rec as usize;
    match r.weighted(&[20, 22, 7, 7, 6, 6, 8, 7, 6, 4, 4, 5, 2, 7, 5, 36]) {
        0 => {
            new_body(r, p, i);
            format!("new body for {name}")
        }
        1 => {
            // Change one number.
            let mut count = 0;
            let target = r.next() as usize;
            for pass in 0..2 {
                let mut k = 0;
                p.fns[i].body.walk(&mut |e| {
                    if let Expr::Lit { .. } = e {
                        if pass == 1 && k == target % count {
                            literal_near(e);
                        }
                        k += 1;
                    }
                });
                count = k;
                if count == 0 {
                    break;
                }
            }
            format!("change a number in {name}")
        }
        2 if p.fns[i].params.len() < 8 => {
            let ty = any(r);
            let at = fixed + r.below(p.fns[i].params.len() + 1 - fixed);
            p.fns[i].params.insert(at, Param { v: 200 + r.below(50) as Var, ty, mutable: r.chance(30), mode: Mode::Val, tied: false });
            calls(p, id, &mut |e| {
                if let Expr::Call(_, a) = e {
                    a.insert(at, generate::value(r, &Prog::empty(), ty))
                }
            });
            if r.chance(50) {
                new_body(r, p, i);
            }
            format!("add parameter {at} to {name}")
        }
        3 if p.fns[i].params.len() > fixed => {
            let at = fixed + r.below(p.fns[i].params.len() - fixed);
            if p.fns[i].params[at].tied && p.fns[i].params.iter().filter(|x| x.tied).count() == 1 {
                return "nothing".into();
            }
            p.fns[i].params.remove(at);
            calls(p, id, &mut |e| {
                if let Expr::Call(_, a) = e {
                    a.remove(at);
                }
            });
            new_body(r, p, i);
            format!("remove parameter {at} of {name}")
        }
        4 if scalar(p.fns[i].ret) => {
            let (old, new) = (p.fns[i].ret, other(r, p.fns[i].ret));
            p.fns[i].ret = new;
            calls(p, id, &mut |e| *e = Expr::Cast(Box::new(std::mem::replace(e, Expr::Unit)), old));
            new_body(r, p, i);
            format!("return type of {name}: {} to {}", old.name(), new.name())
        }
        5 if p.fns[i].params.iter().skip(fixed).any(|x| scalar(x.ty) && x.mode == Mode::Val) => {
            let at = fixed + p.fns[i].params.iter().skip(fixed).position(|x| scalar(x.ty) && x.mode == Mode::Val).unwrap();
            let new = other(r, p.fns[i].params[at].ty);
            p.fns[i].params[at].ty = new;
            calls(p, id, &mut |e| {
                if let Expr::Call(_, a) = e {
                    a[at] = Expr::Cast(Box::new(a[at].clone()), new)
                }
            });
            new_body(r, p, i);
            format!("type of parameter {at} of {name} to {}", new.name())
        }
        6 => {
            let rec = r.chance(20);
            let mut f = generate::signature(r, p, String::new(), rec);
            if f.owner.is_none() {
                f.name = free_name(r, p, &f);
            }
            let at = r.below(n + 1);
            let group = if f.rec { vec![f.clone()] } else { vec![] };
            f.body = generate::body(r, p, &f, at, &group, 30);
            let s = generate::call_stmt(r, p, &f);
            let label = format!("add {}", f.name);
            p.fns.insert(at, f);
            let k = r.below(p.mains[0].stmts.len() + 1);
            p.mains[0].stmts.insert(k, s);
            label
        }
        7 if n > 2 => {
            let ret = p.fns.remove(i).ret;
            if ret.split().1 == Mode::Val {
                let zero = plain_value(p, ret, 1);
                calls(p, id, &mut |e| *e = zero.clone());
            } else {
                p.fns.retain(|f| !is_test(f) || !has_call(&f.body, id));
                new_callers(r, p, id);
            }
            format!("remove {name}")
        }
        8 => {
            let new = free_name(r, p, &p.fns[i]);
            p.fns[i].name = new.clone();
            format!("rename {name} to {new}")
        }
        9 => {
            // Two functions trade names; callers follow.
            let home = |f: &Func| f.owner.map(|o| o.0);
            let c: Vec<usize> = (0..n).filter(|&j| j != i && home(&p.fns[j]) == home(&p.fns[i])).collect();
            if c.is_empty() {
                return "nothing".into();
            }
            let j = *r.pick(&c);
            let second = std::mem::replace(&mut p.fns[j].name, name.clone());
            p.fns[i].name = second.clone();
            format!("swap the names {name} and {second}")
        }
        10 => {
            p.fns.iter_mut().map(|f| &mut f.key).chain(p.structs.iter_mut().map(|s| &mut s.key)).chain(p.consts.iter_mut().map(|c| &mut c.key)).for_each(|k| *k = r.next() as u32);
            "reorder all items".into()
        }
        11 => {
            let k = r.below(p.mains[0].stmts.len() + 1);
            if r.chance(50) && k < p.mains[0].stmts.len() {
                p.mains[0].stmts.remove(k);
            } else {
                let s = generate::call_stmt(r, p, &p.fns[i]);
                p.mains[0].stmts.insert(k, s);
            }
            "change main".into()
        }
        13 if p.fns[i].params.iter().skip(fixed).any(|x| x.mode == Mode::Val) => {
            // Callers pass something new.
            let c: Vec<usize> = (fixed..p.fns[i].params.len()).filter(|&k| p.fns[i].params[k].mode == Mode::Val).collect();
            let at = *r.pick(&c);
            let new = near(r, p.fns[i].params[at].ty);
            p.fns[i].params[at].ty = new;
            let decls = p.clone();
            calls(p, id, &mut |e| {
                if let Expr::Call(_, a) = e {
                    a[at] = generate::value(r, &decls, new)
                }
            });
            new_body(r, p, i);
            format!("type of parameter {at} of {name} to something like it")
        }
        14 if p.fns[i].ret.split().1 == Mode::Val => {
            // Callers no longer look at the result.
            let old = plain_value(p, p.fns[i].ret, 1);
            p.fns[i].ret = near(r, p.fns[i].ret);
            calls(p, id, &mut |e| {
                let call = std::mem::replace(e, Expr::Unit);
                *e = Expr::Block(Block { stmts: vec![Stmt::Expr(call, true)], tail: Some(Box::new(old.clone())) });
            });
            new_body(r, p, i);
            format!("return type of {name} to something like it")
        }
        15 => {
            let follow = r.chance(50);
            let c: Vec<usize> = (0..n).filter(|&i| p.fns[i].ret.split().1 != Mode::Val).collect();
            let tries: Vec<usize> = (0..5).map(|_| if c.is_empty() || r.chance(30) { i } else { *r.pick(&c) }).collect();
            tries.into_iter().find_map(|i| edit_borrows(r, p, i, follow)).unwrap_or("nothing".into())
        }
        _ => {
            p.style = r.next() | 1;
            "new comments and spacing everywhere".into()
        }
    }
}

/// Every place where a constant or field is read keeps its type, whatever the new one is.
fn cast_reads(p: &mut Prog, old: Ty, is_it: impl Fn(&Expr) -> bool) {
    p.walk_up(&mut |e| {
        if is_it(e) {
            *e = Expr::Cast(Box::new(std::mem::replace(e, Expr::Unit)), old);
        }
    });
}

fn edit_declaration(r: &mut Rng, p: &mut Prog) -> String {
    let k = r.below(p.structs.len());
    let (sid, name) = (p.structs[k].id, p.structs[k].name.clone());
    let fields = p.structs[k].fields.len();
    if !p.structs[k].variants.is_empty() && r.chance(70) {
        return edit_variants(r, p, k);
    }
    let kind = r.weighted(&[16, 10, 10, 8, 8, 8, 10, 6, 6, 8, 6, 8, 14]);
    match kind {
        0 if p.structs[k].variants.is_empty() => {
            // At the front it moves all the others in memory.
            let ty = any(r);
            let id = p.id();
            let taken: Vec<String> = p.structs[k].fields.iter().map(|f| f.name.clone()).collect();
            let field = Field { id, name: generate::fresh_name(r, &generate::FIELDS, |n| taken.iter().any(|t| t == n)), ty, public: r.chance(30) };
            let label = format!("add field {} to {name}", field.name);
            let at = r.below(fields + 1);
            add_field(r, p, k, at, field);
            if no_copy(p) { label + UNSURE } else { label }
        }
        1 if fields > 0 => {
            let i = r.below(fields);
            let (id, label) = (p.structs[k].fields[i].id, format!("remove field {} of {name}", p.structs[k].fields[i].name));
            let before = p.clone();
            let short = remove_field(p, k, i);
            again(r, &before, p, &about(id));
            if returned(r, p) || short { label + UNSURE } else { label }
        }
        2 if fields > 0 => {
            let i = r.below(fields);
            let taken: Vec<String> = p.structs[k].fields.iter().map(|f| f.name.clone()).collect();
            let new = generate::fresh_name(r, &generate::FIELDS, |n| taken.iter().any(|t| t == n));
            let old = std::mem::replace(&mut p.structs[k].fields[i].name, new.clone());
            format!("rename field {old} of {name} to {new}")
        }
        3 if fields > 1 => {
            // Same code everywhere, other places in memory.
            let (i, j) = (r.below(fields), r.below(fields));
            p.structs[k].fields.swap(i, j);
            format!("swap fields {i} and {j} of {name}")
        }
        4 if fields > 1 => {
            // Same declaration but for two names: every use now means the other field.
            let (i, j) = (r.below(fields), r.below(fields));
            let f = &mut p.structs[k].fields;
            let a = f[i].name.clone();
            f[i].name = std::mem::replace(&mut f[j].name, a);
            format!("swap the names of fields {i} and {j} of {name}")
        }
        5 => {
            let new = format!("{}{}", ["P", "S", "T", "Node"][r.below(4)], r.below(4));
            if p.structs.iter().any(|s| s.name == new) {
                return "nothing".into();
            }
            p.structs[k].name = new.clone();
            format!("rename struct {name} to {new}")
        }
        6 => {
            let s = p.structs[k].clone();
            p.structs[k].derives = generate::derives(r, p, &s);
            format!("derives of {name}{UNSURE}")
        }
        7 => {
            // A function moves to the other `impl` block, or that block moves.
            let c: Vec<usize> = (0..p.fns.len()).filter(|&i| p.fns[i].owner.is_some()).collect();
            if c.is_empty() {
                return "nothing".into();
            }
            let f = &mut p.fns[*r.pick(&c)];
            f.owner = f.owner.map(|o| (o.0, o.1 ^ 1));
            f.key = r.next() as u32;
            format!("move {} to another impl block", f.name)
        }
        8 => {
            let size = 1 + r.below(8);
            let s = if generate::choices() && r.chance(40) { generate::new_enum(r, p) } else { generate::new_struct(r, p, size) };
            let label = format!("add struct {}", s.name);
            p.structs.push(s);
            label
        }
        9 if !p.consts.is_empty() => {
            let c = r.below(p.consts.len());
            // Only earlier constants, or it could contain itself.
            let mut before = p.clone();
            before.consts.truncate(c);
            p.consts[c].value = generate::const_value(r, &before, p.consts[c].ty);
            format!("value of {}", p.consts[c].name)
        }
        10 if !p.consts.is_empty() => {
            let c = r.below(p.consts.len());
            let (id, old, new) = (p.consts[c].id, p.consts[c].ty, *r.pick(&INTS));
            let mut fixed = !scalar(old);
            p.patterns(&mut |x| fixed |= *x == Pat::Const(id));
            if fixed {
                return "nothing".into();
            }
            p.consts[c].ty = new;
            let mut before = p.clone();
            before.consts.truncate(c);
            p.consts[c].value = generate::const_value(r, &before, new);
            for later in c + 1..p.consts.len() {
                p.consts[later].value.walk_up(&mut |e| {
                    if *e == Expr::Const(id) {
                        *e = Expr::Cast(Box::new(Expr::Const(id)), old);
                    }
                });
            }
            cast_reads(p, old, |e| *e == Expr::Const(id));
            format!("type of {}: {} to {}", p.consts[c].name, old.name(), new.name())
        }
        12 if fields > 0 => {
            // Such as Vec<i32> to Vec<i64>. The old field goes, a new one of the same name comes, and
            // some function makes use of it.
            let i = r.below(fields);
            let mut f = p.structs[k].fields[i].clone();
            let (before, id) = (p.clone(), f.id);
            let short = remove_field(p, k, i);
            (f.id, f.ty) = (p.id(), near(r, f.ty));
            let label = format!("type of field {} of {name}", f.name);
            add_field(r, p, k, i, f);
            again(r, &before, p, &about(id));
            let lost = no_copy(p);
            let users: Vec<usize> = (0..plain(p)).filter(|&i| p.fns[i].params.iter().any(|x| x.ty == Ty::S(sid)) || p.fns[i].ret == Ty::S(sid)).collect();
            if !users.is_empty() {
                let i = *r.pick(&users);
                new_body(r, p, i);
            }
            if returned(r, p) || lost || short { label + UNSURE } else { label }
        }
        _ => {
            let ty = if r.chance(12) { Ty::F64 } else if r.chance(10) { Ty::F32 } else if r.chance(20) { Ty::Text } else { *r.pick(&INTS) };
            let c = generate::new_const(r, p, ty);
            let label = format!("add constant {}", c.name);
            p.consts.push(c);
            label
        }
    }
}

/// Do the same as `redo`, where the patterns stood `before` they were changed.
fn again(r: &mut Rng, before: &Prog, p: &mut Prog, used: &dyn Fn(&Pat) -> bool) {
    let mark = Pat::Const(u32::MAX);
    let mut hit = vec![];
    before.clone().patterns(&mut |x| hit.push(used(x)));
    if !hit.contains(&true) {
        return;
    }
    // A pattern that nobody writes shows `redo` the places.
    for (f, old) in p.fns.iter_mut().map(|f| &mut f.body).chain(&mut p.mains).zip(before.fns.iter().map(|f| &f.body).chain(&before.mains)) {
        let mut hit = false;
        old.clone().patterns(&mut |x| hit |= used(x));
        if hit {
            f.stmts.push(Stmt::Split(mark.clone(), Expr::Unit, None));
        }
    }
    redo(r, p, &|x| *x == mark);
    p.mains[0].stmts.retain(|s| !matches!(s, Stmt::Split(Pat::Const(u32::MAX), ..)));
}

/// Changes to what an enum may be. Those that need another `match` get one half of the time;
/// otherwise rustc is asked.
fn edit_variants(r: &mut Rng, p: &mut Prog, k: usize) -> String {
    let (sid, name) = (p.structs[k].id, p.structs[k].name.clone());
    let n = p.structs[k].variants.len();
    let i = r.below(n);
    let v = p.structs[k].variants[i].clone();
    let own: Vec<u32> = p.structs[k].variants.iter().map(|v| v.id).collect();
    let any_of = |x: &Pat| matches!(x, Pat::Parts(v, _) if own.contains(v));
    let follow = r.chance(50);
    match r.weighted(&[14, 12, 10, 10, 8, 12, 10, 6]) {
        0 => {
            let shape = if p.structs[k].variants.iter().any(|v| v.number.is_some()) { Shape::Plain } else { *r.pick(&[Shape::Plain, Shape::Tuple, Shape::Named]) };
            let s = p.structs[k].clone();
            let new = generate::new_variant(r, p, &s, shape);
            let label = format!("add variant {} to {name}", new.name);
            p.structs[k].variants.insert(r.below(n + 1), new);
            let _ = no_copy(p);
            if follow {
                redo(r, p, &any_of);
            }
            label + UNSURE
        }
        1 if n > 1 => {
            let before = p.clone();
            remove_variant(p, k, i);
            again(r, &before, p, &about(v.id));
            format!("remove variant {} of {name}{UNSURE}", v.name)
        }
        2 => {
            let taken = p.structs[k].variants.clone();
            let new = generate::fresh_name(r, &generate::VARIANTS, |n| taken.iter().any(|v| v.name == n));
            p.structs[k].variants[i].name = new.clone();
            format!("rename variant {} of {name} to {new}", v.name)
        }
        3 if n > 1 => {
            // Same code everywhere, other numbers. Two may then be the same.
            p.structs[k].variants.swap(i, (i + 1) % n);
            format!("swap variants of {name}{UNSURE}")
        }
        4 if p.structs[k].all_fields().next().is_none() => {
            p.structs[k].variants[i].number = if r.chance(30) { None } else { Some(r.below(200) as i64 - 50) };
            format!("number of {} in {name}{UNSURE}", v.name)
        }
        5 if !p.structs[k].variants.iter().any(|v| v.number.is_some()) => {
            let field = Field { id: p.id(), name: generate::fresh_name(r, &generate::FIELDS, |n| v.fields.iter().any(|f| f.name == n)), ty: any(r), public: false };
            let (id, ty, at) = (field.id, field.ty, r.below(v.fields.len() + 1));
            let to = &mut p.structs[k].variants[i];
            to.fields.insert(at, field);
            if to.shape == Shape::Plain {
                to.shape = if r.chance(50) { Shape::Tuple } else { Shape::Named };
            }
            let decls = p.clone();
            p.walk(&mut |e| match e {
                Expr::Variant { id: x, parts, .. } if *x == v.id => parts.insert(at, (id, generate::value(r, &decls, ty))),
                _ => {}
            });
            let _ = no_copy(p);
            format!("add a part to {} of {name}{UNSURE}", v.name)
        }
        6 if !v.fields.is_empty() => {
            let j = r.below(v.fields.len());
            let before = p.clone();
            remove_part(p, k, i, j);
            again(r, &before, p, &about(v.fields[j].id));
            format!("remove a part of {} in {name}{UNSURE}", v.name)
        }
        _ if v.shape != Shape::Plain => {
            // `A(1, 2)` or `A { x: 1, y: 2 }`
            let to = &mut p.structs[k].variants[i];
            to.shape = if v.shape == Shape::Tuple { Shape::Named } else { Shape::Tuple };
            for j in 0..to.fields.len() {
                to.fields[j].name = format!("p{j}");
            }
            let order: Vec<u32> = to.fields.iter().map(|f| f.id).collect();
            p.walk(&mut |e| match e {
                Expr::Variant { id, parts, .. } if *id == v.id => parts.sort_by_key(|x| order.iter().position(|f| *f == x.0)),
                _ => {}
            });
            format!("other brackets for {} of {name}{UNSURE}", v.name)
        }
        _ => {
            let users: Vec<usize> = (0..plain(p)).filter(|&i| p.fns[i].params.iter().any(|x| x.ty == Ty::S(sid)) || p.fns[i].ret == Ty::S(sid)).collect();
            if users.is_empty() {
                return "nothing".into();
            }
            let i = *r.pick(&users);
            new_body(r, p, i);
            format!("new body for {}, which knows {name}", p.fns[i].name)
        }
    }
}

/// Put a field into struct number `k`, and a value for it wherever one is made.
fn add_field(r: &mut Rng, p: &mut Prog, k: usize, at: usize, field: Field) {
    let (sid, id, ty) = (p.structs[k].id, field.id, field.ty);
    p.structs[k].fields.insert(at, field);
    let decls = p.clone();
    p.walk(&mut |e| match e {
        Expr::New(s, v) if *s == sid => {
            let at = r.below(v.len() + 1);
            v.insert(at, (id, generate::value(r, &decls, ty)));
        }
        _ => {}
    });
}

/// Write it to where it is run. The tree of modules has a folder for itself.
fn put(file: &Path, s: &Shown) { if file.ends_with("main.tovi") { write_program(file, &(s.text.clone(), s.files.clone())) } else { write(file, &s.text) } }

struct Shown {
    label: String,
    text: String,
    /// More files, for the tree of modules.
    files: Vec<(String, String)>,
    /// Exit code and output of `run` and exit code of `test`, when known.
    expect: Option<(Vec<u8>, i32, i32)>,
}

struct Session {
    good: Prog,
    /// Functions holding an invalid line.
    poison: Vec<(u32, &'static str)>,
    prefix: String,
    old: Vec<Prog>,
}

impl Session {
    fn new(r: &mut Rng, functions: usize) -> Session {
        let (mut p, _) = generate::program(r, functions, 0);
        p.fns.retain(|f| !is_test(f));
        // A few tests, each comparing one call with its present result.
        for k in 0..3 {
            let f = r.pick(&p.fns).clone();
            let s = generate::call_stmt(r, &p, &f);
            let one = Block { stmts: vec![s.clone()], tail: None };
            let End::Done(out, 0, _) = interp::run_block(&p, &one, interp::FUEL / 10) else { continue };
            let Stmt::Expr(Expr::Print(_, parts), _) = s else { continue };
            let Some(Part::Arg(call, _)) = parts.into_iter().nth(1) else { continue };
            let text = String::from_utf8_lossy(&out).into_owned();
            let v = text.strip_prefix(&format!("{} ", f.name)).and_then(|t| t.strip_suffix('\n')).unwrap_or("").to_string();
            let want = match (f.ret, v.parse::<i128>()) {
                (Ty::Bool, _) => Expr::Bool(v == "true"),
                (Ty::Str | Ty::Text, _) => Expr::Text(v, 0),
                (t, _) if !t.is_int() => continue,
                (t, Ok(n)) if n < 0 => Expr::Neg(Box::new(Expr::lit(n.unsigned_abs(), t))),
                (t, Ok(n)) => Expr::lit(n as u128, t),
                _ => continue,
            };
            let body = Block { stmts: vec![Stmt::Expr(Expr::AssertCmp(true, Box::new(call), Box::new(want), vec![]), true)], tail: None };
            let key = r.next() as u32;
            let id = p.id();
            p.fns.push(Func { id, name: format!("t{k}"), owner: None, params: vec![], ret: Ty::Unit, body, rec: false, head: "#[test]\n".into(), key });
        }
        settle(&mut p);
        Session { good: p, poison: vec![], prefix: String::new(), old: vec![] }
    }
    fn items(&self, p: &Prog) -> Vec<(u32, String)> {
        let mut p = p.clone();
        for (id, line) in &self.poison {
            if let Some(f) = p.fns.iter_mut().find(|f| f.id == *id) {
                let at = f.body.stmts.len() / 2;
                f.body.stmts.insert(at, Stmt::Comment(line.to_string()));
            }
        }
        p.items(0)
    }
    fn render(&self, p: &Prog) -> String {
        self.join(self.items(p))
    }
    fn join(&self, items: Vec<(u32, String)>) -> String {
        self.prefix.clone() + &items.into_iter().map(|x| x.1).collect::<String>()
    }
    fn show(&self, label: String) -> Shown {
        let bad = self.poison.iter().any(|(n, _)| self.good.fns.iter().any(|f| f.id == *n));
        let expect = if bad {
            Some((vec![], 1, 1))
        } else {
            let tests = self.good.fns.iter().filter(|f| is_test(f));
            let ok = tests.fold(true, |ok, t| ok & matches!(interp::run_block(&self.good, &t.body, interp::FUEL), End::Done(_, 0, _)));
            match interp::run_main(&self.good, 0) {
                End::Done(out, code, _) => Some((out, code, !ok as i32)),
                _ => None,
            }
        };
        Shown { label, text: self.render(&self.good), expect, files: vec![] }
    }
    /// An edit after which the program still ends in reasonable time. Without the last part of
    /// the result it is valid; with it, rustc refuses the program.
    fn next_edit(&mut self, t: &Tools, r: &mut Rng) -> (Prog, String, bool) {
        loop {
            let mut p = self.good.clone();
            let label = edit(r, &mut p);
            settle(&mut p);
            if !p.fns.iter().all(|f| p.callable(&f.params, f.ret)) {
                continue;
            }
            if label.ends_with(UNSURE) {
                let file = t.fresh("rs");
                write(&file, p.text(0));
                let ok = t.judge_check(&file).is_ok();
                let _ = std::fs::remove_file(&file);
                if !ok {
                    return (p, label, false);
                }
                if label.ends_with(STALE) {
                    continue;
                }
            }
            let tests_end = p.fns.iter().filter(|f| is_test(f)).all(|t| matches!(interp::run_block(&p, &t.body, interp::FUEL), End::Done(..)));
            match interp::run_main(&p, 0) {
                End::Done(_, 0, _) if tests_end => return (p, label, true),
                // Panics are fine, but they hide everything after them.
                End::Done(..) if tests_end && r.chance(20) => return (p, label, true),
                _ => {}
            }
        }
    }
    fn step(&mut self, t: &Tools, r: &mut Rng) -> Shown {
        // With an error on show, often move it: a cached message must not keep its old place.
        let kind = if !self.poison.is_empty() && r.chance(25) { 4 } else { r.weighted(&[50, 10, 10, 8, 7, 5, 3, 7]) };
        match kind {
            0 => {
                let (p, label, valid) = self.next_edit(t, r);
                if !valid {
                    // The next save goes back to the version before.
                    return Shown { label: format!("{label}, but it was needed"), text: self.render(&p), expect: Some((vec![], 1, 1)), files: vec![] };
                }
                self.old.push(std::mem::replace(&mut self.good, p));
                self.show(label)
            }
            1 => {
                // Save halfway: some items are already new, the rest is still old.
                let (p, label, valid) = self.next_edit(t, r);
                let (old, mut half) = (self.items(&self.good), self.items(&p));
                let pct = [15, 50, 85][r.below(3)];
                half.retain_mut(|(id, text)| match old.iter().find(|o| o.0 == *id) {
                    Some(o) => {
                        if r.chance(pct) {
                            *text = o.1.clone();
                        }
                        true
                    }
                    None => !r.chance(pct),
                });
                let text = self.join(half);
                if valid {
                    self.old.push(std::mem::replace(&mut self.good, p));
                }
                Shown { label: format!("half of: {label}"), text, expect: None, files: vec![] }
            }
            2 => {
                // rustc skips tests in a normal build, so an error there would prove nothing.
                let names: Vec<&Func> = self.good.fns.iter().filter(|f| !is_test(f)).collect();
                let (f, name) = { let f = r.pick(&names); (f.id, f.name.clone()) };
                let line = *r.pick(&POISON);
                self.poison.push((f, line));
                self.show(format!("break {name} with `{line}`"))
            }
            3 => {
                self.poison.clear();
                self.show("fix everything".into())
            }
            4 => {
                self.prefix = match r.below(4) {
                    0 => String::new(),
                    1 => format!("{}// moved down\n", self.prefix),
                    _ => "\n".repeat(1 + r.below(5)),
                };
                self.show("move everything up or down".into())
            }
            5 if !self.old.is_empty() => {
                let k = r.below(self.old.len());
                let p = self.old[k].clone();
                self.old.push(std::mem::replace(&mut self.good, p));
                self.show(format!("go back to version {k}"))
            }
            6 => self.show("save without a change".into()),
            _ => {
                // Any damage at all, put right by the next save.
                let mut b = self.render(&self.good).into_bytes();
                let i = r.below(b.len());
                match r.below(3) {
                    0 => b.truncate(i),
                    1 => drop(b.drain(i..(i + 1 + r.below(30)).min(b.len()))),
                    _ => b.insert(i, *r.pick(b"{}();\"/*x1=")),
                }
                Shown { label: "damage the text".into(), text: String::from_utf8_lossy(&b).into_owned(), expect: None, files: vec![] }
            }
        }
    }
}

/// Differences between the background process and a build from nothing.
fn compare(t: &Tools, file: &Path, kinds: &[&[&str]], expect: &Option<(Vec<u8>, i32, i32)>) -> Option<String> {
    for k in kinds {
        // Wrapping arithmetic and damaged text can make a program endless.
        let may_hang = k[0] == "run" && (expect.is_none() || k.contains(&"--release"));
        let secs = if may_hang { 8 } else { 20 };
        let warm = t.tovi(k, file, secs);
        let cold = t.tovi(&[*k, &["--no-daemon"]].concat(), file, secs);
        if may_hang && warm.timed_out && cold.timed_out {
            continue;
        }
        for (name, o) in [("with the background process", &warm), ("with --no-daemon", &cold)] {
            if o.timed_out || o.signal.is_some() || o.code == Some(2) {
                return Some(format!("tovi {} {name}: {}\n{}", k.join(" "), o.status(), clip(&o.err_text(), 500)));
            }
        }
        // `test` may skip tests an edit cannot reach, so only its verdict must agree.
        let same = warm.code == cold.code && (k[0] == "test" || (warm.stdout == cold.stdout && warm.stderr == cold.stderr));
        if !same {
            let show = |o: &Out| format!("{}\nstdout: {}\nstderr: {}", o.status(), clip(&o.out_text(), 700), clip(&o.err_text(), 700));
            return Some(format!("tovi {} differs\n== background process: {}\n== --no-daemon: {}", k.join(" "), show(&warm), show(&cold)));
        }
        // The model checks its arithmetic, and release code does not.
        if let Some((out, code, test)) = expect && !k.contains(&"--release") {
            let bad = match k[0] {
                "run" => cold.code != Some(*code) || cold.stdout != *out,
                "test" => cold.code != Some(*test),
                _ => cold.code != Some((*code == 1) as i32),
            };
            if bad {
                return Some(format!("tovi {}: both agree, but not with the expected exit code {}\n{}\n{}", k.join(" "), if k[0] == "test" { test } else { code }, cold.status(), clip(&cold.err_text(), 700)));
            }
        }
    }
    None
}

/// Random edits of methods, associated items, traits, impls (Deref, operators, Drop, Copy,
/// IntoIterator, From/`?`, Display, blanket impls) and derives, checked against `--no-daemon`.
struct TraitSession {
    extras: [bool; 11],
    toggles: [bool; 8],
    use_for: bool,
}

impl TraitSession {
    const BASE: &'static str = "
use std::fmt;
use std::ops::{Add, Deref, Index};
#[derive(Clone, Copy, PartialEq, Debug)]
struct K(i32);
struct Wrap { k: K }
struct Outer(K);
struct Seq { n: i32 }
struct E1(i32);
struct E2(i32);
trait Size {
    fn size(&self) -> i32 { 10 }
    fn tag() -> i32 { 3 }
}
impl Size for K {
    fn size(&self) -> i32 { self.0 }
}
impl Deref for Outer {
    type Target = K;
    fn deref(&self) -> &K { &self.0 }
}
impl Index<usize> for Outer {
    type Output = i32;
    fn index(&self, _i: usize) -> &i32 { &self.0.0 }
}
impl Add for K {
    type Output = K;
    fn add(self, o: K) -> K { K(self.0 + o.0) }
}
impl fmt::Display for K {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, \"K({})\", self.0) }
}
impl From<E1> for E2 {
    fn from(e: E1) -> E2 { E2(e.0 + 1) }
}
impl Iterator for Seq {
    type Item = i32;
    fn next(&mut self) -> Option<i32> {
        if self.n <= 0 { None } else { self.n -= 1; Some(self.n) }
    }
}
fn make_wrap() -> Wrap { Wrap { k: K(4) } }
fn generic<T>(k: &K, _t: T) -> i32 { k.size() + K::tag() }
fn try_conv(x: i32) -> Result<i32, E2> {
    let r: Result<i32, E1> = if x < 0 { Err(E1(x)) } else { Ok(x) };
    let v = r?;
    Ok(v)
}
fn use_all(k: K, o: &Outer) -> i32 {
    let _w = make_wrap();
    let a = k + K(1);
    let eq = (a == K(2)) as i32;
    let s = format!(\"{a}\");
    let c = |x: &K| x.size();
    let b = Box::new(a);
    let mut sum = 0;
    for x in Seq { n: 3 } { sum += x; }
    c(&a) + o.deref().size() + o[0] + b.size() + generic(&a, 0i32) + eq + s.len() as i32 + sum + try_conv(k.0).is_ok() as i32
}
fn main() {
    let o = Outer(K(5));
    println!(\"{}\", use_all(K(1), &o));
}
";
    const EXTRAS: [(&'static str, &'static str); 11] = [
        ("inherent K::size", "impl K { fn size(&self) -> i32 { self.0 * 100 } }\n"),
        ("inherent K::tag", "impl K { fn tag() -> i32 { 99 } }\n"),
        ("assoc const K::SCALE", "impl K { const SCALE: i32 = 7; }\n"),
        ("inherent K::clone", "impl K { fn clone(&self) -> K { K(self.0 + 50) } }\n"),
        ("inherent Outer::size", "impl Outer { fn size(&self) -> i32 { 777 } }\n"),
        ("impl Drop for Wrap", "impl Drop for Wrap { fn drop(&mut self) { println!(\"dw {}\", self.k.0); } }\n"),
        ("impl Drop for K", "impl Drop for K { fn drop(&mut self) { println!(\"dk {}\", self.0); } }\n"),
        ("blanket Extra", "trait Extra { fn size(&self) -> i32 { 5 } }\nimpl<T> Extra for T {}\n"),
        ("impl Ping for i32", "trait Ping { fn ping(&self) -> i32; }\nimpl Ping for i32 { fn ping(&self) -> i32 { *self } }\n"),
        ("impl Size for Outer", "impl Size for Outer { fn size(&self) -> i32 { 42 } }\n"),
        ("const shadow", "const x: i32 = 12;\n"),
    ];
    const TOGGLES: [(&'static str, &'static str, &'static str); 8] = [
        ("drop Copy derive", "#[derive(Clone, Copy, PartialEq, Debug)]", "#[derive(Clone, PartialEq, Debug)]"),
        ("drop PartialEq derive", "#[derive(Clone, Copy, PartialEq, Debug)]", "#[derive(Clone, Copy, Debug)]"),
        ("use default Size::size", "    fn size(&self) -> i32 { self.0 }", ""),
        ("change Add body", "K(self.0 + o.0)", "K(self.0 + o.0 + 10)"),
        ("remove Display", "impl fmt::Display for K {\n    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, \"K({})\", self.0) }\n}", ""),
        ("remove From", "impl From<E1> for E2 {\n    fn from(e: E1) -> E2 { E2(e.0 + 1) }\n}", ""),
        ("remove Deref", "impl Deref for Outer {\n    type Target = K;\n    fn deref(&self) -> &K { &self.0 }\n}", ""),
        ("remove Iterator", "impl Iterator for Seq {\n    type Item = i32;\n    fn next(&mut self) -> Option<i32> {\n        if self.n <= 0 { None } else { self.n -= 1; Some(self.n) }\n    }\n}", ""),
    ];

    fn new() -> Self { Self { extras: [false; 11], toggles: [false; 8], use_for: true } }

    fn render(&self) -> String {
        let mut src = Self::BASE.to_string();
        for (&on, &(_, a, b)) in self.toggles.iter().zip(&Self::TOGGLES) {
            if on { src = src.replace(a, b); }
        }
        if !self.use_for {
            src = src.replace("for x in Seq { n: 3 } { sum += x; }", "sum += 3;");
        }
        for (&on, &(_, ex)) in self.extras.iter().zip(&Self::EXTRAS) {
            if on { src.push_str(ex); }
        }
        src
    }

    fn step(&mut self, r: &mut Rng) -> Shown {
        let label = match r.below(10) {
            0 => {
                self.extras = [false; 11];
                self.toggles = [false; 8];
                self.use_for = true;
                "reset trait/impl file".to_string()
            }
            1..=5 => {
                let k = r.below(Self::EXTRAS.len());
                self.extras[k] = !self.extras[k];
                format!("{} {}", if self.extras[k] { "add" } else { "remove" }, Self::EXTRAS[k].0)
            }
            6..=8 => {
                let k = r.below(Self::TOGGLES.len());
                self.toggles[k] = !self.toggles[k];
                format!("toggle {}", Self::TOGGLES[k].0)
            }
            _ => {
                self.use_for = !self.use_for;
                "toggle for loop".to_string()
            }
        };
        Shown { label, text: self.render(), expect: None, files: vec![] }
    }
}

/// Random edits of a file with one of several texts in each place: hidden types, methods in front of those of traits,
/// and what the headers of `impl`s reach through names. The tests of the engine go through the same.
struct PlaceSession {
    /// Which of the programs in the file.
    program: usize,
    now: Vec<usize>,
    turned: bool,
    /// The last one without errors.
    good: (Vec<usize>, bool),
}

impl PlaceSession {
    const PROGRAMS: usize = 6;
    fn places(program: usize) -> Vec<Vec<&'static str>> {
        let text = include_str!("../../tovi/src/edits.txt").split("//#\n").nth(program).unwrap();
        text.split("//@\n").map(|p| p.split("//|\n").collect()).collect()
    }
    fn new(program: usize) -> Self {
        let now = vec![0; Self::places(program).len()];
        Self { program, good: (now.clone(), false), now, turned: false }
    }
    fn render(&self) -> String {
        let mut texts: Vec<&str> = Self::places(self.program).iter().zip(&self.now).map(|(p, &i)| p[i]).collect();
        if self.turned { texts.reverse() }
        texts.concat()
    }
    /// `right`: was the last one without errors?
    fn step(&mut self, r: &mut Rng, right: bool) -> Shown {
        if right { self.good = (self.now.clone(), self.turned) } else if r.chance(75) { (self.now, self.turned) = self.good.clone() }
        let places = Self::places(self.program);
        let open: Vec<usize> = (0..places.len()).filter(|&i| places[i].len() > 1).collect();
        let mut label = String::new();
        for _ in 0..*r.pick(&[1, 1, 2, 4]) {
            // The names stand first, and matter most.
            let i = open[r.below(open.len()).min(r.below(open.len()))];
            self.now[i] = r.below(places[i].len());
            label += &format!("place {i} has text {}; ", self.now[i]);
        }
        if r.chance(12) { self.turned = !self.turned; label += "all turned around" }
        Shown { label, text: self.render(), expect: None, files: vec![] }
    }
}

/// While somebody writes one of two programs into the folder again and again, in both ways, every answer is that for one of them,
/// or for an empty file in between, if they differ in one file. Afterwards the answer is that for what stands there.
fn beside_a_writer(t: &Tools, file: &Path, texts: [&Program; 2]) -> Option<String> {
    let path = |p: &str| file.parent().unwrap().join(p);
    let others = |a: usize| texts[a].1.iter().filter(move |f| !texts[1 - a].1.contains(f));
    let (new, old) = (others(1).collect::<Vec<_>>(), others(0).collect::<Vec<_>>());
    let changed: Vec<std::path::PathBuf> = (texts[0].0 != texts[1].0).then(|| file.to_path_buf()).into_iter().chain(new.iter().chain(&old).map(|f| path(&f.0))).collect();
    // The same program twice: then its first file is what is written.
    let changed = if changed.is_empty() { vec![file.to_path_buf()] } else { changed };
    let sure = changed.iter().all(|c| *c == changed[0]);
    let run = |args: &[&str]| { let o = t.tovi(args, file, 20); (o.code, o.stdout.clone(), o.err_text()) };
    let right: Vec<_> = [None, Some(texts[0]), Some(texts[1])].iter().map(|p| {
        write_program(file, p.unwrap_or(texts[0]));
        if p.is_none() && let Some(c) = changed.first() { write(c, "") }
        run(&["run", "--no-daemon"])
    }).collect();
    let over = std::sync::atomic::AtomicBool::new(false);
    let other = file.parent().unwrap().join("text.new");
    let place = |p: &Path, text: &str, rename: bool| if rename { write(&other, text); let _ = std::fs::rename(&other, p); } else { write(p, text) };
    let bad = std::thread::scope(|s| {
        s.spawn(|| for i in 0usize.. {
            if over.load(std::sync::atomic::Ordering::Relaxed) { break }
            let (now, rename) = (texts[i % 2], i / 2 % 2 == 1);
            if sure {
                let text = now.1.iter().find(|f| Some(&path(&f.0)) == changed.first()).map_or(&now.0, |f| &f.1);
                place(changed.first().map_or(file, |c| c), text, rename);
            } else {
                if i % 8 == 7 { write_program(file, now) }
                for (p, text) in &now.1 { place(&path(p), text, rename) }
                place(file, &now.0, rename);
            }
            std::thread::sleep(std::time::Duration::from_micros(200 + i as u64 % 7 * 300));
        });
        let bad = (0..12).map(|_| run(&["run"])).find(|o| if sure { !right.contains(o) } else { o.0.is_none_or(|c| c == 2) });
        over.store(true, std::sync::atomic::Ordering::Relaxed);
        bad
    });
    if let Some(o) = bad { return Some(format!("beside a writer: an answer for no version of the file: {o:?}")) }
    for (i, text) in texts.iter().enumerate() {
        write_program(file, text);
        let o = run(&["run"]);
        if o != right[i + 1] { return Some(format!("after a writer: {o:?}
and not {:?}", right[i + 1])) }
    }
    None
}

const ALL: [&[&str]; 4] = [&["run"], &["run", "--release"], &["check", "--json"], &["test"]];

/// A failed template used to leave a failed specialization without any
/// dependencies, so restoring exactly the original file never recovered.
fn repaired_templates(t: &Tools) -> Option<String> {
    let file = t.fresh("tovi");
    let (plain, writer) = include_str!("../../tovi/src/writers.txt").split_once("//|\n").unwrap();
    for text in [plain, writer, plain] {
        write(&file, text);
        if let Some(problem) = compare(t, &file, &ALL, &None) {
            return Some(format!("writer edit, now {text}: {problem}"));
        }
    }
    for (item, call) in [
        ("fn twice(f: impl Fn(i32)->i32)->i32 { BAD f(f(1)) }", "twice(|x|x+1)"),
        ("fn show<T: std::fmt::Debug>(x:T)->i32 { BAD println!(\"{:?}\",x); 3 }", "show(1)"),
        ("struct S<T>(T); impl<T> S<T> { fn f(&self)->i32 { BAD 3 } }", "S(1).f()"),
        ("trait A {fn f(&self)->i32{ BAD 3 }} struct S; impl A for S {}", "S.f()"),
        ("trait A {fn f(&self)->i32;} struct S<T>(T); impl<T> A for S<T>{fn f(&self)->i32{ BAD 3 }}", "S(1).f()"),
    ] {
        let src = format!("{item} fn main(){{println!(\"{{}}\",{call});}} #[test] fn works(){{assert_eq!({call},3);}}");
        for bad in ["let n:i32=true;", "let n=String::new();let m=n;drop(n);", "let n=1i32;n.missing;", "let = ;"] {
            for replacement in ["", bad, ""] {
                let text = src.replace("BAD", replacement);
                write(&file, &text);
                let expected = if replacement.is_empty() {
                    let output = if call == "show(1)" { b"1\n3\n".to_vec() } else { b"3\n".to_vec() };
                    Some((output, 0, 0))
                } else {
                    Some((vec![], 1, 1))
                };
                if let Some(problem) = compare(t, &file, &ALL, &expected) {
                    return Some(format!("generic edit {bad:?} in {item}, now {text}: {problem}"));
                }
            }
        }
    }
    let _ = std::fs::remove_file(file);
    None
}

pub fn main(t: &Tools, o: &Options) -> i32 {
    t.tovi_stop();
    if let Some(problem) = repaired_templates(t) {
        t.tovi_stop();
        eprintln!("{problem}");
        return 1;
    }
    let steps = Mutex::new((0usize, 0usize));
    let failures: Mutex<Vec<String>> = Mutex::default();
    parallel(o.cases, o.jobs, |i| {
        let seed = case_seed(o.seed, i);
        let mut r = Rng::new(seed);
        // Two model-checked files, a trait/method/impl file and one with several texts in each place take turns.
        let mut files: Vec<(Session, std::path::PathBuf, Vec<Shown>)> =
            (0..2).map(|_| (Session::new(&mut r, o.functions), t.fresh("tovi"), vec![])).collect();
        let mut trait_file = (TraitSession::new(), t.fresh("tovi"), Vec::<Shown>::new());
        let mut place_file = (PlaceSession::new(i % PlaceSession::PROGRAMS), t.fresh("tovi"), Vec::<Shown>::new());
        // A tree of modules, and the last one without errors.
        let tree_folder = t.fresh("tree");
        let tree_file = (tree_folder.join("main.tovi"), &mut Vec::<Shown>::new());
        let right = |text: &str| { write_program(&tree_file.0, &(text.into(), vec![])); t.tovi(&["check", "--no-daemon"], &tree_file.0, 20).code == Some(0) };
        let mut tree = Tree::new(&mut |n| r.below(n), 30, &mut |text| right(text));
        if r.chance(75) { tree.place(&mut |n| r.below(n), true) }
        let mut good = tree.clone();
        for step in 0..o.edits {
            let pick = if step < 5 { step } else { r.weighted(&[5, 2, 3, 6, 8]) };
            let (file, history, shown) = if pick == 4 {
                let mut label = String::from("first tree of modules");
                if !tree_file.1.is_empty() {
                    if right(&tree.text()) { good = tree.clone() } else if r.chance(75) { tree = good.clone() }
                    label = (0..*r.pick(&[1, 1, 2, 4])).map(|_| if r.chance(20) { tree.place(&mut |n| r.below(n), false); "a module in another place; ".into() } else { tree.edit(&mut |n| r.below(n)) }).collect();
                }
                (&mut tree_file.0.clone(), &mut *tree_file.1, { let (text, files) = tree.files(); Shown { label, text, expect: None, files } })
            } else if pick == 2 {
                let (ts, file, history) = &mut trait_file;
                let shown = if history.is_empty() {
                    Shown { label: "first trait/impl version".into(), text: ts.render(), expect: None, files: vec![] }
                } else {
                    ts.step(&mut r)
                };
                (file, history, shown)
            } else if pick == 3 {
                let (ps, file, history) = &mut place_file;
                let shown = if history.is_empty() {
                    Shown { label: "first version of the places".into(), text: ps.render(), expect: None, files: vec![] }
                } else {
                    ps.step(&mut r, t.tovi(&["check", "--no-daemon"], file, 20).code == Some(0))
                };
                (file, history, shown)
            } else {
                let (s, file, history) = &mut files[pick];
                let shown = if history.is_empty() { s.show("first version".into()) } else { s.step(t, &mut r) };
                (file, history, shown)
            };
            put(file, &shown);
            let kinds: Vec<&[&str]> = match r.below(10) {
                0..3 => vec![ALL[0]],
                3..5 => vec![ALL[1]],
                5..8 => vec![ALL[1], ALL[0]],
                _ => vec![ALL[2], ALL[0], ALL[1]],
            };
            let bad = compare(t, file, &kinds, &shown.expect);
            let label = shown.label.clone();
            let known = shown.expect.is_some();
            history.push(shown);
            {
                let mut s = steps.lock().unwrap();
                s.0 += 1;
                s.1 += known as usize;
            }
            if let Some(note) = bad {
                let dir = t.failures.join(format!("incremental_{seed}"));
                let _ = std::fs::remove_dir_all(&dir);
                let mut log = String::new();
                for (n, h) in history.iter().enumerate() {
                    put(&dir.join(if h.files.is_empty() { format!("{n:03}.tovi") } else { format!("{n:03}/main.tovi") }), h);
                    log += &format!("{n:03} {}\n", h.label);
                }
                // Often the last two versions are enough to show the fault.
                let short = history.len() > 1 && {
                    let folder = t.fresh("tree");
                    let file = folder.join("main.tovi");
                    let ok = history[history.len() - 2..].iter().map(|h| {
                        put(&file, h);
                        compare(t, &file, &ALL, &None).is_some()
                    });
                    let bad = ok.last() == Some(true);
                    let _ = std::fs::remove_dir_all(&folder);
                    bad
                };
                let text = format!("seed {seed}, edit {step}: {label}\nlast two versions alone show it: {short}\n{note}\nevery version: {}\n", dir.display());
                write(&dir.join("report.txt"), format!("{text}\n{log}"));
                eprintln!("--- {text}");
                let mut f = failures.lock().unwrap();
                f.push(format!("{label}: {}", dir.join("report.txt").display()));
                if f.len() >= o.stop_after {
                    return false;
                }
                break;
            }
        }
        if let Some(note) = beside_a_writer(t, &tree_file.0, [&good.files(), &tree.files()]) {
            let path = t.failures.join(format!("incremental_writer_{seed}"));
            for (n, p) in [good.files(), tree.files()].iter().enumerate() { write_program(&path.join(format!("{n}/main.tovi")), p) }
            failures.lock().unwrap().push(format!("{note} {}", path.display()));
        }
        let _ = std::fs::remove_dir_all(&tree_folder);
        // rustc confirms that the model behind the expected results is right.
        for (s, file, history) in &files {
            if history.is_empty() {
                continue;
            }
            write(file, s.good.text(0));
            let want = t.judge_run(file);
            let model = interp::run_main(&s.good, 0);
            let agree = matches!((&want, &model), (Ok(w), End::Done(out, code, _)) if w.stdout == *out && w.code == Some(*code));
            if !agree {
                let path = t.failures.join(format!("incremental_model_{seed}.tovi"));
                write(&path, s.good.text(0));
                failures.lock().unwrap().push(format!("TOOL BUG, rustc disagrees with the model: {} {}", path.display(), want.err().map_or(String::new(), |e| first_error(&e))));
            }
            let _ = std::fs::remove_file(file);
        }
        let _ = std::fs::remove_file(&trait_file.1);
        let _ = std::fs::remove_file(&place_file.1);
        true
    });
    t.tovi_stop();
    let failures = failures.into_inner().unwrap();
    let steps = steps.into_inner().unwrap();
    println!("{} edits checked, {} of them also against a known answer (seed {})", steps.0, steps.1, o.seed);
    println!("PROBLEMS: {}", failures.len());
    for f in &failures {
        println!("  {f}");
    }
    if failures.is_empty() {
        0
    } else if failures.iter().all(|f| f.starts_with("TOOL")) {
        3
    } else {
        1
    }
}
