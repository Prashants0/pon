//! Make a failing program small. A candidate counts only if rustc still accepts it
//! and Tovi still fails in the same way.
use crate::ast::*;
use crate::fuzz::{self, Kind, differ, tovi_run, signature};
use crate::interp::{self, End};
use crate::util::*;
use std::time::{Duration, Instant};

struct Shrinker<'a> {
    t: &'a Tools,
    mode: fuzz::Mode,
    kind: Kind,
    end: Instant,
    last: Option<(Out, Out)>,
    /// First error line of the original failure, so a crash does not turn into another crash.
    sig: Option<String>,
    /// Ask rustc about every step. Otherwise trust the interpreter for wrong results and
    /// ask rustc only now and then: it takes far longer than everything else.
    strict: bool,
    /// The smallest program rustc has confirmed.
    sure: Prog,
}

pub fn shrink(t: &Tools, p: Prog, mode: fuzz::Mode, kind: Kind, limit: Duration) -> Option<(Prog, Out, Out)> {
    let mut s = Shrinker { t, mode, kind, end: Instant::now() + limit, last: None, sig: None, strict: true, sure: p.clone() };
    if !s.fails(&p) {
        return None;
    }
    s.sig = s.last.as_ref().map(|x| signature(kind, &x.1));
    s.strict = !matches!(kind, Kind::Wrong | Kind::Leak | Kind::Memory);
    let mut p = p;
    let mut plain = p.clone();
    plain.style = 0;
    plain.structs.iter_mut().for_each(|s| s.key = 0);
    plain.consts.iter_mut().for_each(|c| c.key = 1);
    for (i, f) in plain.fns.iter_mut().enumerate() {
        f.key = i as u32 + 2;
        f.head.clear();
    }
    plain.walk(&mut |e| match e {
        Expr::Lit { style, .. } | Expr::Char(_, style) | Expr::Text(_, style) => *style = 0,
        _ => {}
    });
    s.take(&mut p, plain);
    loop {
        let before = p.clone();
        let passes: [fn(&mut Shrinker, &mut Prog); 11] = [
            |s, p| s.statements(p, 1),
            |s, p| s.functions(p),
            |s, p| s.stubs(p),
            |s, p| s.functions(p),
            |s, p| s.statements(p, usize::MAX),
            |s, p| s.expressions(p),
            |s, p| s.patterns(p),
            |s, p| s.params(p),
            |s, p| s.fields(p),
            |s, p| s.arrays(p),
            |s, p| s.declarations(p),
        ];
        for pass in passes {
            pass(&mut s, &mut p);
            s.confirm(&mut p);
        }
        if p == before || Instant::now() > s.end {
            break;
        }
    }
    let (want, got) = s.last?;
    Some((p, want, got))
}

impl Shrinker<'_> {
    fn fails(&mut self, p: &Prog) -> bool {
        if Instant::now() > self.end {
            return false;
        }
        // Cheap checks first: skip programs that are invalid or never end. One that ends early may
        // leave memory behind.
        let model = interp::run_main(p, 0);
        if !matches!(model, End::Done(..)) || self.kind == Kind::Leak && !matches!(model, End::Done(_, 0, "")) {
            return false;
        }
        let file = self.t.fresh("tovi");
        write(&file, p.text(0));
        let r = self.fails_file(&file, &model);
        let _ = std::fs::remove_file(&file);
        r
    }
    fn fails_file(&mut self, file: &std::path::Path, model: &End) -> bool {
        let got = tovi_run(self.t, self.mode, file);
        if let End::Done(out, code, _) = model {
            // The model says nothing about stderr.
            let guess = Out { code: Some(*code), stdout: out.clone(), stderr: got.stderr.clone(), ..Out::default() };
            if differ(&guess, &got) != Some(self.kind).filter(|k| *k != Kind::Message) {
                return false;
            }
        }
        if self.sig.as_ref().is_some_and(|s| *s != signature(self.kind, &got)) {
            return false;
        }
        if !self.strict {
            return true;
        }
        let Ok(want) = self.t.judge_run(file) else { return false };
        if differ(&want, &got) != Some(self.kind) || self.t.release && matches!(self.kind, Kind::Wrong | Kind::Timeout) && self.t.plain_agrees(file, &got) {
            return false;
        }
        self.last = Some((want, got));
        true
    }
    /// Check the progress of a quick pass with rustc, and undo it if rustc objects.
    fn confirm(&mut self, p: &mut Prog) {
        if self.strict || *p == self.sure {
            return;
        }
        let (end, strict) = (self.end, self.strict);
        self.end = Instant::now() + Duration::from_secs(60);
        self.strict = true;
        if self.fails(p) {
            self.sure = p.clone();
            self.strict = strict;
        } else {
            *p = self.sure.clone();
        }
        self.end = end;
    }
    /// Replace whole bodies by one value.
    fn stubs(&mut self, p: &mut Prog) {
        for i in 0..p.fns.len() {
            for n in 0..2 {
                let mut q = p.clone();
                q.fns[i].body = Block::value(plain_value(p, p.fns[i].ret, n));
                if self.take(p, q) {
                    break;
                }
            }
        }
    }
    fn take(&mut self, p: &mut Prog, q: Prog) -> bool {
        if q != *p && self.fails(&q) {
            *p = q;
            return true;
        }
        false
    }
    fn functions(&mut self, p: &mut Prog) {
        // First everything `main` cannot reach, then one by one.
        let mut keep = vec![];
        let mut todo = vec![];
        let calls = |b: &Block, todo: &mut Vec<u32>| {
            b.clone().walk(&mut |e| {
                if let Expr::Call(n, _) = e {
                    todo.push(*n)
                }
            })
        };
        calls(&p.mains[0], &mut todo);
        while let Some(n) = todo.pop() {
            if !keep.contains(&n) {
                if let Some(f) = p.fns.iter().find(|f| f.id == n) {
                    calls(&f.body, &mut todo);
                }
                keep.push(n);
            }
        }
        let mut q = p.clone();
        q.fns.retain(|f| keep.contains(&f.id));
        self.take(p, q);
        let mut i = 0;
        while i < p.fns.len() {
            let mut q = p.clone();
            q.fns.remove(i);
            if !self.take(p, q) {
                i += 1;
            }
        }
    }
    fn statements(&mut self, p: &mut Prog, limit: usize) {
        let mut at = 0;
        // Visit blocks by number; the numbering survives removals inside a block.
        while let Some(n) = with_block(p, at, |b| b.stmts.len()) {
            let mut size = n;
            while size > 0 {
                let mut i = 0;
                while i < with_block(p, at, |b| b.stmts.len()).unwrap_or(0) {
                    let mut q = p.clone();
                    with_block(&mut q, at, |b| b.stmts.drain(i..(i + size).min(b.stmts.len())).count());
                    if !self.take(p, q) {
                        i += size;
                    }
                }
                size /= 2;
            }
            at += 1;
            if at >= limit || Instant::now() > self.end {
                return;
            }
        }
    }
    fn expressions(&mut self, p: &mut Prog) {
        let mut at = 0;
        loop {
            let Some(e) = with_expr(p, at, |e| e.clone()) else { return };
            let mut done = false;
            for c in simpler(p, &e) {
                let mut q = p.clone();
                with_expr(&mut q, at, |e| *e = c);
                if self.take(p, q) {
                    done = true;
                    break;
                }
            }
            if !done {
                at += 1;
            }
            if Instant::now() > self.end {
                return;
            }
        }
    }
    /// Ask less of every pattern.
    fn patterns(&mut self, p: &mut Prog) {
        let mut at = 0;
        loop {
            let mut n = 0;
            let mut found = None;
            p.clone().patterns(&mut |x| {
                if n == at {
                    found = Some(x.clone());
                }
                n += 1;
            });
            let Some(old) = found else { return };
            let mut all = vec![];
            match old {
                Pat::Wild => {}
                Pat::Bind { v, mode, word, mutable, sub: Some(sub) } => {
                    all.push(*sub);
                    all.push(Pat::Bind { v, mode, word, mutable, sub: None });
                }
                Pat::Parts(id, parts) => {
                    all.push(Pat::Wild);
                    all.extend((0..parts.len()).filter(|_| id < INNER).map(|i| Pat::Parts(id, parts.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).collect())));
                }
                Pat::Or(v) => all.extend(v),
                Pat::Ref(p) => all.extend([Pat::Wild, *p]),
                _ => all.push(Pat::Wild),
            }
            let done = all.into_iter().any(|new| {
                let mut q = p.clone();
                let mut n = 0;
                let mut new = Some(new);
                q.patterns(&mut |x| {
                    if n == at {
                        *x = new.take().unwrap_or(Pat::Wild);
                        // What is below it has other numbers now.
                        n = usize::MAX / 2;
                    }
                    n += 1;
                });
                self.take(p, q)
            });
            at += !done as usize;
            if Instant::now() > self.end {
                return;
            }
        }
    }
    /// Remove one field everywhere. What read it gets a plain value instead.
    fn fields(&mut self, p: &mut Prog) {
        for s in 0..p.structs.len() {
            let mut i = 0;
            while i < p.structs[s].fields.len() {
                let mut q = p.clone();
                remove_field(&mut q, s, i);
                if !self.take(p, q) {
                    i += 1;
                }
            }
            let mut i = 0;
            while i < p.structs[s].variants.len() {
                let mut q = p.clone();
                remove_variant(&mut q, s, i);
                if self.take(p, q) {
                    continue;
                }
                let mut k = 0;
                while k < p.structs[s].variants[i].fields.len() {
                    let mut q = p.clone();
                    remove_part(&mut q, s, i, k);
                    if !self.take(p, q) {
                        k += 1;
                    }
                }
                let mut q = p.clone();
                q.structs[s].variants[i].number = None;
                self.take(p, q);
                i += 1;
            }
        }
    }
    /// Shorten arrays, one type at a time.
    fn arrays(&mut self, p: &mut Prog) {
        let mut all = vec![];
        let mut q = p.clone();
        q.arrays.clear();
        q.structs.iter().for_each(|s| s.all_fields().for_each(|f| all.push(f.ty)));
        q.fns.iter().for_each(|f| all.extend(f.params.iter().map(|p| p.ty).chain([f.ret])));
        q.walk(&mut |e| match e {
            Expr::Arr(t, v) => all.push(arr(*t, v.len())),
            Expr::Repeat(t, _, n) => all.push(arr(*t, *n)),
            _ => {}
        });
        let mut i = 0;
        while i < all.len() {
            all.extend(all[i].item());
            i += 1;
        }
        all.dedup();
        for t in all {
            let Ty::A(a) = t else { continue };
            for n in [1, a.1 / 2, a.1 - 1] {
                if n == 0 || n >= a.1 {
                    continue;
                }
                let mut q = p.clone();
                q.walk(&mut |e| match e {
                    Expr::Arr(t, v) if *t == a.0 && v.len() == a.1 => v.truncate(n),
                    Expr::Repeat(t, _, m) if *t == a.0 && *m == a.1 => *m = n,
                    _ => {}
                });
                q.map_types(&|x| if x == t { arr(a.0, n) } else { x });
                if self.take(p, q) {
                    break;
                }
            }
        }
    }
    /// Structs and constants nobody needs any more, and derives.
    fn declarations(&mut self, p: &mut Prog) {
        let mut q = p.clone();
        q.arrays.clear();
        self.take(p, q);
        let mut i = p.structs.len();
        while i > 0 {
            i -= 1;
            let mut q = p.clone();
            q.structs.remove(i);
            if self.take(p, q) {
                continue;
            }
            for n in 0..4 {
                let mut q = p.clone();
                let d = &mut q.structs[i].derives;
                *[&mut d.copy, &mut d.clone, &mut d.debug, &mut d.eq][n] = false;
                self.take(p, q);
            }
        }
        let mut i = p.consts.len();
        while i > 0 {
            i -= 1;
            let mut q = p.clone();
            q.consts.remove(i);
            if !self.take(p, q) {
                let mut q = p.clone();
                q.consts[i].value = plain_value(p, p.consts[i].ty, 1);
                self.take(p, q);
            }
        }
    }
    /// Remove one parameter everywhere.
    fn params(&mut self, p: &mut Prog) {
        for f in 0..p.fns.len() {
            let mut i = 0;
            while i < p.fns[f].params.len() {
                let mut q = p.clone();
                q.fns[f].params.remove(i);
                let id = q.fns[f].id;
                q.walk(&mut |e| {
                    if let Expr::Call(n, args) = e {
                        if *n == id && i < args.len() {
                            args.remove(i);
                        }
                    }
                });
                if !self.take(p, q) {
                    i += 1;
                }
            }
        }
    }
}

fn with_expr<T>(p: &mut Prog, at: usize, f: impl FnOnce(&mut Expr) -> T) -> Option<T> {
    let (mut n, mut f, mut out) = (0, Some(f), None);
    p.walk(&mut |e| {
        if n == at {
            if let Some(f) = f.take() {
                out = Some(f(e));
            }
        }
        n += 1;
    });
    out
}

fn with_block<T>(p: &mut Prog, at: usize, f: impl FnOnce(&mut Block) -> T) -> Option<T> {
    let (mut n, mut f, mut out) = (0, Some(f), None);
    let mut visit = |b: &mut Block| {
        if n == at {
            if let Some(f) = f.take() {
                out = Some(f(b));
            }
        }
        n += 1;
    };
    for m in &mut p.mains {
        m.blocks(&mut visit);
    }
    for x in &mut p.fns {
        x.body.blocks(&mut visit);
    }
    out
}

/// A value made of zeros, or of ones.
pub fn plain_value(p: &Prog, t: Ty, n: u64) -> Expr {
    match t {
        Ty::Unit => Expr::Unit,
        Ty::Bool => Expr::Bool(n > 0),
        Ty::F64 => Expr::lit((n as f64).to_bits() as u128, t),
        Ty::F32 => Expr::lit((n as f32).to_bits() as u128, t),
        Ty::S(_) | Ty::O(_) | Ty::Re(_) | Ty::T(_) if !matches!(t, Ty::S(s) if p.get(s).is_none_or(|s| s.variants.is_empty())) => {
            // The variant with the least in it, or for `n` of 1 what is most like a value.
            let mut all = p.choices(t);
            all.sort_by_key(|c| c.1.len());
            let (id, parts) = all.swap_remove(if t.made() && n > 0 && all[0].0 == NONE { 1 } else { 0 });
            let parts: Vec<(u32, Expr)> = parts.into_iter().map(|(f, t)| (f, plain_value(p, t, n))).collect();
            if id == 0 { Expr::Tuple(parts.into_iter().map(|x| x.1).collect()) } else { Expr::Variant { ty: t, id, parts, typed: t.made() } }
        }
        Ty::Fail(k) => crate::gen_::failure(k),
        Ty::S(s) => Expr::New(s, p.get(s).map_or(vec![], |s| s.fields.iter().map(|f| (f.id, plain_value(p, f.ty, n))).collect())),
        Ty::A(a) => Expr::Arr(a.0, (0..a.1).map(|_| plain_value(p, a.0, n)).collect()),
        Ty::Char => Expr::Char(['0', '1'][n as usize & 1], 0),
        Ty::Text => Expr::Text(["", "a"][n as usize & 1].into(), 0),
        Ty::Str => Expr::Make("from", vec![plain_value(p, Ty::Text, n)]),
        Ty::V(t) => Expr::VecOf { ty: *t, items: (0..n).map(|_| plain_value(p, *t, n)).collect(), how: 0, typed: true },
        Ty::R((t, Mode::Str)) => plain_value(p, *t, n),
        Ty::R((t, mode)) => Expr::Ref(mode.writes(), Box::new(plain_value(p, if mode.slice() { arr(*t, 1) } else { *t }, n))),
        t => Expr::lit(n as u128, t),
    }
}

/// Take field `i` out of struct `s` and out of all code.
/// True if some `&mut` may now refer to a value without a place, which may not live long enough.
pub fn remove_field(p: &mut Prog, s: usize, i: usize) -> bool {
    let mut short = false;
    let f = p.structs[s].fields.remove(i);
    let zero = plain_value(p, f.ty, 0);
    p.patterns(&mut |x| if let Pat::Parts(_, v) = x { v.retain(|x| x.0 != f.id) });
    p.walk_up(&mut |e| match e {
        Expr::New(_, v) => v.retain(|x| x.0 != f.id),
        Expr::Field(_, id) if *id == f.id => *e = zero.clone(),
        // An assignment to it leaves only the work of finding the value.
        Expr::Assign(to, v) | Expr::OpAssign(_, to, v) if !to.is_place() => {
            let v = std::mem::replace(&mut **v, Expr::Unit);
            *e = Expr::Block(Block::stmt(v));
        }
        // A method can work on a value without a place, an operator cannot.
        Expr::Meth(name @ "+=", v) if !v[0].is_place() => *name = "push_str",
        Expr::Ref(true, v) => short |= !v.is_place(),
        _ => {}
    });
    short
}

/// The same for part `k` of a variant.
pub fn remove_part(p: &mut Prog, s: usize, i: usize, k: usize) {
    let v = &mut p.structs[s].variants[i];
    let f = v.fields.remove(k).id;
    if v.fields.is_empty() {
        v.shape = Shape::Plain;
    }
    p.patterns(&mut |x| if let Pat::Parts(_, v) = x { v.retain(|x| x.0 != f) });
    p.walk(&mut |e| if let Expr::Variant { parts, .. } = e { parts.retain(|x| x.0 != f) });
}
/// Take away variant `i`. Another one stands in for it, and arms for it are gone.
pub fn remove_variant(p: &mut Prog, s: usize, i: usize) {
    let v = p.structs[s].variants.remove(i).id;
    if p.structs[s].variants.is_empty() {
        return;
    }
    let other = plain_value(p, Ty::S(p.structs[s].id), 0);
    p.patterns(&mut |x| if let Pat::Or(all) = x { all.retain(|x| !matches!(x, Pat::Parts(id, _) if *id == v)) });
    p.walk_up(&mut |e| match e {
        Expr::Variant { id, .. } if *id == v => *e = other.clone(),
        Expr::Match(_, arms) => arms.retain(|a| !matches!(&a.pat, Pat::Parts(id, _) if *id == v) && a.pat != Pat::Or(vec![])),
        _ => {}
    });
}

/// Smaller things to try in place of `e`. Wrong types are harmless: they are refused.
fn simpler(p: &Prog, e: &Expr) -> Vec<Expr> {
    let mut out = vec![];
    if let Expr::Lit { v, ty: Ty::F64, .. } = e {
        let v = f64::from_bits(*v as u64);
        // Few digits are simpler than many.
        let short = |x: f64| format!("{x}").len();
        return [0.0, 1.0, 2.0, 0.5, v.trunc()].iter().filter(|w| short(**w) < short(v)).map(|w| Expr::lit(w.to_bits() as u128, Ty::F64)).collect();
    }
    if let Expr::Lit { v, ty: Ty::F32, .. } = e {
        let v = f32::from_bits(*v as u32);
        let short = |x: f32| format!("{x}").len();
        return [0.0f32, 1.0, 2.0, 0.5, v.trunc()].iter().filter(|w| short(**w) < short(v)).map(|w| Expr::lit(w.to_bits() as u128, Ty::F32)).collect();
    }
    if let Expr::Lit { v, ty, suffix, style } = e {
        for w in [0, 1, 2, v / 2] {
            if w < *v {
                out.push(Expr::Lit { v: w, ty: *ty, suffix: *suffix, style: *style });
            }
        }
        return out;
    }
    match e {
        Expr::Bool(_) | Expr::Unit | Expr::Var(_) | Expr::Const(_) | Expr::Known(..) | Expr::Char(..) | Expr::Continue | Expr::Break(None) | Expr::Return(None) => return out,
        Expr::Block(b) => {
            if let (true, Some(t)) = (b.stmts.is_empty(), &b.tail) {
                out.push((**t).clone());
            }
        }
        Expr::If(_, t, other) => {
            out.push(Expr::Block(t.clone()));
            out.extend(other.iter().map(|x| (**x).clone()));
        }
        Expr::Match(a, arms) => {
            for i in 0..arms.len() {
                let mut less = arms.clone();
                less.remove(i);
                out.push(Expr::Match(a.clone(), less));
                if arms[i].guard.is_some() {
                    let mut less = arms.clone();
                    less[i].guard = None;
                    out.push(Expr::Match(a.clone(), less));
                }
            }
        }
        Expr::Matches(a, p, Some(_)) => out.push(Expr::Matches(a.clone(), p.clone(), None)),
        Expr::Print(_, parts) | Expr::Format(parts) | Expr::Panic(parts) | Expr::Assert(_, parts) | Expr::AssertCmp(.., parts) => {
            for i in 0..parts.len() {
                let mut q = e.clone();
                if let Expr::Print(_, p) | Expr::Format(p) | Expr::Panic(p) | Expr::Assert(_, p) | Expr::AssertCmp(.., p) = &mut q {
                    p.remove(i);
                }
                out.push(q);
            }
        }
        Expr::Text(t, style) => {
            let n = t.chars().count();
            for i in 0..n {
                out.push(Expr::Text(t.chars().enumerate().filter(|c| c.0 != i).map(|c| c.1).collect(), *style));
            }
            return out;
        }
        Expr::VecOf { ty, items, how, typed } => {
            for i in 0..items.len() {
                let mut q = items.clone();
                q.remove(i);
                out.push(Expr::VecOf { ty: *ty, items: q, how: *how, typed: true });
            }
            if *typed {
                out.push(Expr::VecOf { ty: *ty, items: items.clone(), how: *how, typed: false });
            }
            out.push(Expr::VecOf { ty: *ty, items: vec![], how: 0, typed: true });
        }
        Expr::Sub(a, x, y, _) if x.is_some() || y.is_some() => {
            out.push(Expr::Sub(a.clone(), None, y.clone(), false));
            out.push(Expr::Sub(a.clone(), x.clone(), None, false));
        }
        _ => {}
    }
    e.clone().children(&mut |c| out.push(c.clone()));
    out.extend([Expr::Bool(true), Expr::Bool(false), Expr::Unit]);
    out.extend(INTS.iter().chain(&[Ty::F32, Ty::F64, Ty::Char, Ty::Text, Ty::Str]).map(|t| plain_value(p, *t, 1)));
    out.extend(p.structs.iter().map(|s| plain_value(p, Ty::S(s.id), 1)));
    if let Expr::Arr(t, v) = e {
        out.push(plain_value(p, arr(*t, v.len()), 1));
    }
    // The number of nodes must fall, or shrinking could go round in circles.
    let size = |e: &Expr| {
        let mut n = 0;
        e.clone().walk(&mut |e| {
            n += 1 + match e {
                Expr::Print(_, p) | Expr::Format(p) | Expr::Panic(p) | Expr::Assert(_, p) | Expr::AssertCmp(.., p) => p.len(),
                Expr::Text(t, _) => t.len(),
                Expr::VecOf { typed, .. } => *typed as usize,
                Expr::Match(_, arms) => arms.len(),
                _ => 0,
            }
        });
        n
    };
    let n = size(e);
    out.retain(|c| size(c) < n);
    out
}
