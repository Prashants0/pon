//! Decides which generated literals may go without a type suffix.
//!
//! It follows rustc's order: types are joined as the function is read top to bottom,
//! and what is still open at the end becomes `i32` or `f64`. Where rustc might know less than
//! this model at some point, the model joins later, so it only errs toward writing a
//! suffix. A mistake here shows up as "rejected by rustc", never as a false alarm.
use crate::ast::*;
use std::collections::HashMap;

/// The type without its reference: what an expression has once the dots and stars are gone.
fn value(t: Ty) -> Ty {
    match t {
        Ty::R((t, mode)) if mode.slice() => vec_of(*t),
        Ty::R((t, _)) => *t,
        t => t,
    }
}

/// What `parse::<T>` answers.
pub fn parsed(name: &str) -> Ty {
    let t = INTS.iter().chain(&[Ty::F32, Ty::F64, Ty::Bool]).find(|t| name[8..].starts_with(t.name()) && name.len() == t.name().len() + 9);
    let t = *t.expect("a type that has a name");
    result(t, Ty::Fail(if t.is_float() { 1 } else if t == Ty::Bool { 2 } else { 0 }))
}

/// What the declarations say: all that one body needs to know about the others.
pub struct Decls {
    fns: HashMap<u32, (Vec<Param>, Ty)>,
    fields: HashMap<u32, Ty>,
    consts: HashMap<u32, Ty>,
    /// The type a variant belongs to.
    variants: HashMap<u32, Ty>,
}

impl Decls {
    pub fn new<'a>(p: &Prog, fns: impl IntoIterator<Item = &'a Func>) -> Decls {
        Decls {
            fns: fns.into_iter().map(|f| (f.id, (f.params.clone(), f.ret))).collect(),
            fields: p.structs.iter().flat_map(|s| s.all_fields().map(|f| (f.id, f.ty))).collect(),
            consts: p.consts.iter().map(|c| (c.id, c.ty)).collect(),
            variants: p.structs.iter().flat_map(|s| s.variants.iter().map(|v| v.id).chain([s.id]).map(|v| (v, Ty::S(s.id)))).collect(),
        }
    }
}

#[derive(Clone)]
enum Known {
    /// Anything but an array, slice or vector.
    Is(Ty),
    /// Type variable of the elements. Lengths are of no interest here.
    Array(usize),
    /// `Option`, `Result` or a tuple of these.
    Made(Kind, Vec<usize>),
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Option,
    Result,
    Tuple,
}
fn made(t: Ty) -> Option<(Kind, Vec<Ty>)> {
    match t {
        Ty::O(t) => Some((Kind::Option, vec![*t])),
        Ty::Re(r) => Some((Kind::Result, vec![r.0, r.1])),
        Ty::T(t) => Some((Kind::Tuple, t.clone())),
        _ => None,
    }
}

struct Infer<'a> {
    d: &'a Decls,
    parent: Vec<usize>,
    known: Vec<Option<Known>>,
    env: Vec<(Var, usize)>,
    ret: Ty,
    /// Type of `break` values, per enclosing loop.
    loops: Vec<usize>,
    /// Literals seen without a suffix, in reading order: type and the type meant.
    /// The same for the elements of empty vectors.
    lits: Vec<(usize, Ty)>,
    /// Whether a type is that of a number literal, and so has a default.
    number: Vec<bool>,
    /// A literal that must get its suffix now.
    force: Option<usize>,
    /// Types used as an index: usize, but rustc may find that out later than here.
    late: Vec<usize>,
}

/// Add suffixes to `body` until every type comes out as the generator meant it.
pub fn settle(params: &[Param], ret: Ty, body: &mut Block, d: &Decls) {
    loop {
        let mut inf = Infer { d, parent: vec![], known: vec![], env: vec![], ret, loops: vec![], lits: vec![], number: vec![], force: None, late: vec![] };
        for p in params {
            let t = inf.of(refer(p.ty, p.mode));
            inf.env.push((p.v, t));
        }
        let t = inf.block(body);
        if let Some(t) = t {
            inf.is(t, ret);
        }
        for t in std::mem::take(&mut inf.late) {
            inf.is(t, Ty::Usize);
        }
        let force = inf.force.or_else(|| {
            let n = inf.lits.len();
            (0..n).find(|&i| !inf.same(inf.lits[i].0, inf.lits[i].1))
        });
        let Some(target) = force else { return };
        let mut i = 0;
        body.walk(&mut |e| {
            if let Some(suffix) = open(e) {
                *suffix |= i == target;
                i += 1;
            }
        });
        debug_assert!(target < i);
    }
}

/// The switch of an expression whose type is not written, but could be.
fn open(e: &mut Expr) -> Option<&mut bool> {
    match e {
        Expr::Lit { suffix, .. } => Some(suffix),
        Expr::VecOf { typed, items, .. } if items.is_empty() => Some(typed),
        Expr::Variant { typed, id: NONE | OK | ERR, .. } => Some(typed),
        _ => None,
    }
    .filter(|x| !**x)
}

impl Infer<'_> {
    /// Whether this came out as wanted.
    fn same(&self, a: usize, want: Ty) -> bool {
        let a = self.root(a);
        match &self.known[a] {
            None => self.number[a] && want == if want == Ty::F64 { Ty::F64 } else { Ty::I32 },
            Some(Known::Is(t)) => *t == value(want),
            Some(Known::Array(e)) => want.item().is_some_and(|t| self.same(*e, t)),
            Some(Known::Made(_, x)) => made(want).is_some_and(|w| x.iter().zip(w.1).all(|(x, t)| self.same(*x, t))),
        }
    }
    /// rustc must know this type by now. If it is that of an open literal, close the last one.
    fn need(&mut self, t: usize) {
        let r = self.root(t);
        if self.known[r].is_none() && self.force.is_none() {
            self.force = (0..self.lits.len()).rev().find(|&i| self.leaves(self.lits[i].0, r));
        }
    }
    /// Whether the type `a` is `r`, or has it as a part, as `Err(x)` has that of the `Ok` it isn't.
    fn leaves(&self, a: usize, r: usize) -> bool {
        self.root(a) == r || self.made(a).is_some_and(|(_, x)| x.iter().any(|x| self.leaves(*x, r)))
    }
    /// The same where a number literal is known well enough.
    fn need_kind(&mut self, t: usize) {
        if !self.number[self.root(t)] {
            self.need(t);
        }
    }
    fn textual(&self, a: usize) -> bool {
        matches!(self.known[self.root(a)], Some(Known::Is(t)) if t.textual())
    }
    fn fresh(&mut self, t: Option<Known>) -> usize {
        self.number.push(false);
        self.parent.push(self.parent.len());
        self.known.push(t);
        self.parent.len() - 1
    }
    fn of(&mut self, t: Ty) -> usize {
        let t = value(t);
        let k = match (t.item(), made(t)) {
            (Some(e), _) => Known::Array(self.of(e)),
            (_, Some((k, all))) => Known::Made(k, all.into_iter().map(|t| self.of(t)).collect()),
            _ => Known::Is(t),
        };
        self.fresh(Some(k))
    }
    fn maybe(&mut self, t: Option<Ty>) -> usize {
        match t {
            Some(t) => self.of(t),
            None => self.fresh(None),
        }
    }
    fn root(&self, mut a: usize) -> usize {
        while self.parent[a] != a {
            a = self.parent[a];
        }
        a
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.parent[a] = b;
            match (self.known[a].clone(), self.known[b].clone()) {
                (Some(Known::Array(x)), Some(Known::Array(y))) => self.join(x, y),
                (Some(Known::Made(_, x)), Some(Known::Made(_, y))) => x.into_iter().zip(y).for_each(|(x, y)| self.join(x, y)),
                (a, None) => self.known[b] = a,
                _ => {}
            }
            self.number[b] |= self.number[a];
        }
    }
    fn is(&mut self, a: usize, t: Ty) {
        let k = self.of(t);
        self.join(a, k);
    }
    fn array(&self, a: usize) -> Option<usize> {
        match self.known[self.root(a)] {
            Some(Known::Array(e)) => Some(e),
            _ => None,
        }
    }
    fn made(&self, a: usize) -> Option<(Kind, Vec<usize>)> {
        match &self.known[self.root(a)] {
            Some(Known::Made(k, x)) => Some((*k, x.clone())),
            _ => None,
        }
    }
    fn make(&mut self, k: Kind, x: Vec<usize>) -> usize {
        self.fresh(Some(Known::Made(k, x)))
    }
    /// Part `i` of the `n` parts that `t` must have.
    fn part(&mut self, t: usize, k: Kind, i: usize, n: usize) -> usize {
        let parts: Vec<usize> = (0..n).map(|_| self.fresh(None)).collect();
        let made = self.make(k, parts.clone());
        self.join(t, made);
        parts[i]
    }
    /// The names of a pattern for a value of type `t` come into scope.
    fn pattern(&mut self, p: &Pat, t: usize) {
        let written = |e: &Expr| match e {
            Expr::Neg(e) if matches!(**e, Expr::Lit { suffix: true, .. }) => if let Expr::Lit { ty, .. } = **e { Some(ty) } else { None },
            Expr::Lit { suffix: true, ty, .. } => Some(*ty),
            _ => None,
        };
        match p {
            Pat::Wild => {}
            Pat::Bind { v, sub, .. } => {
                self.env.push((*v, t));
                sub.iter().for_each(|p| self.pattern(p, t));
            }
            Pat::Lit(e) => written(e).into_iter().for_each(|ty| self.is(t, ty)),
            Pat::Range(x, y, _) => [x, y].into_iter().flatten().filter_map(|e| written(e)).for_each(|ty| self.is(t, ty)),
            Pat::Const(c) => self.d.consts.get(c).into_iter().for_each(|ty| self.is(t, *ty)),
            Pat::Ref(p) => self.pattern(p, t),
            Pat::Tuple(v) => (0..v.len()).for_each(|i| {
                let x = self.part(t, Kind::Tuple, i, v.len());
                self.pattern(&v[i], x)
            }),
            Pat::Parts(id, parts) => {
                self.d.variants.get(id).into_iter().for_each(|ty| self.is(t, *ty));
                for (f, p) in parts {
                    let x = match (*id, self.d.fields.get(f).copied()) {
                        (SOME, _) => self.part(t, Kind::Option, 0, 1),
                        (OK | ERR, _) => self.part(t, Kind::Result, (*id == ERR) as usize, 2),
                        (_, ty) => self.maybe(ty),
                    };
                    self.pattern(p, x);
                }
            }
            // All of them have the same names.
            Pat::Or(v) => {
                let n = self.env.len();
                for p in v {
                    let old = self.env.split_off(n);
                    self.pattern(p, t);
                    for x in old {
                        if let Some(y) = self.env[n..].iter().find(|y| y.0 == x.0).map(|y| y.1) {
                            self.join(x.1, y);
                        }
                    }
                }
            }
        }
    }
    /// Methods of numbers, `Option` and `Result`, and those that make one.
    fn choice(&mut self, name: &str, of: usize, args: &[Expr]) -> Option<Option<usize>> {
        let parts = self.made(of);
        let item = self.array(of);
        let number = self.number[self.root(of)] || matches!(self.known[self.root(of)], Some(Known::Is(t)) if t.is_int());
        let option = |g: &mut Self, t: Ty| g.of(crate::ast::option(t));
        let arg = |g: &mut Self, t: Option<usize>| {
            let x = g.expr(&args[1])?;
            t.into_iter().for_each(|t| g.join(x, t));
            Some(x)
        };
        let out = match (name, &parts) {
            ("unwrap" | "expect" | "unwrap_or_default", Some((_, x))) => {
                args[1..].iter().for_each(|a| { self.expr(a); });
                x[0]
            }
            ("unwrap_or", Some((_, x))) => {
                arg(self, Some(x[0]));
                x[0]
            }
            ("unwrap_err" | "expect_err", Some((_, x))) => {
                args[1..].iter().for_each(|a| { self.expr(a); });
                x[1]
            }
            ("ok", Some((_, x))) => self.make(Kind::Option, vec![x[0]]),
            ("err", Some((_, x))) => self.make(Kind::Option, vec![x[1]]),
            ("ok_or", Some((_, x))) => {
                let Some(e) = arg(self, None) else { return Some(None) };
                self.make(Kind::Result, vec![x[0], e])
            }
            ("or" | "xor", Some(_)) => {
                arg(self, Some(of));
                of
            }
            ("and", Some(_)) => return Some(arg(self, None)),
            ("as_ref" | "as_mut" | "copied" | "cloned" | "take", Some(_)) => of,
            ("as_deref", Some(_)) => option(self, Ty::Text),
            ("insert" | "replace", Some((_, x))) => {
                arg(self, Some(x[0]));
                of
            }
            ("pop" | "first" | "last" | "first_mut" | "last_mut", _) if item.is_some() => self.make(Kind::Option, vec![item.unwrap()]),
            ("get" | "get_mut", _) if item.is_some() => {
                self.at(&args[1]);
                self.make(Kind::Option, vec![item.unwrap()])
            }
            ("binary_search", _) => {
                arg(self, item);
                self.of(crate::ast::result(Ty::Usize, Ty::Usize))
            }
            ("find" | "rfind", _) => {
                arg(self, None);
                option(self, Ty::Usize)
            }
            ("split_once" | "rsplit_once", _) => {
                arg(self, None);
                option(self, tuple(vec![Ty::Text; 2]))
            }
            ("strip_prefix" | "strip_suffix", _) => {
                arg(self, None);
                option(self, Ty::Text)
            }
            ("chars().next" | "chars().last", _) => option(self, Ty::Char),
            ("chars().nth", _) => {
                self.number(&args[1]);
                option(self, Ty::Char)
            }
            ("to_digit", _) => {
                self.expect(&args[1], Ty::U32);
                option(self, Ty::U32)
            }
            ("abs" | "swap_bytes" | "reverse_bits", _) => of,
            ("leading_zeros" | "trailing_zeros" | "count_ones" | "count_zeros" | "leading_ones" | "trailing_ones", _) => self.of(Ty::U32),
            ("pow" | "rotate_left" | "rotate_right", _) => {
                self.expect(&args[1], Ty::U32);
                of
            }
            (n, _) if number && args.len() == 2 => {
                arg(self, Some(of));
                match n.split('_').next() {
                    Some("checked") => self.make(Kind::Option, vec![of]),
                    Some("overflowing") => {
                        let b = self.of(Ty::Bool);
                        self.make(Kind::Tuple, vec![of, b])
                    }
                    _ => of,
                }
            }
            (n, _) if n.starts_with("parse::") => {
                let t = parsed(n);
                self.of(t)
            }
            _ => return None,
        };
        Some(Some(out))
    }
    fn expect(&mut self, e: &Expr, t: Ty) {
        if let Some(a) = self.expr(e) {
            self.is(a, t);
        }
    }
    /// `None` means the block never finishes.
    fn block(&mut self, b: &Block) -> Option<usize> {
        let n = self.env.len();
        let mut ends = false;
        for s in &b.stmts {
            match s {
                Stmt::Let { v, ty, typed, init, .. } => {
                    let t = match init {
                        Some(e) => {
                            let t = self.expr(e);
                            ends |= t.is_none();
                            t.unwrap_or_else(|| self.of(*ty))
                        }
                        None => self.fresh(None),
                    };
                    if *typed {
                        self.is(t, *ty);
                    }
                    self.env.push((*v, t));
                }
                Stmt::Split(p, e, other) => {
                    let t = self.expr(e);
                    ends |= t.is_none();
                    other.iter().for_each(|o| { self.expr(o); });
                    let t = t.unwrap_or_else(|| self.fresh(None));
                    self.pattern(p, t);
                }
                Stmt::Expr(e, _) => ends |= self.expr(e).is_none(),
                _ => {}
            }
        }
        let r = match &b.tail {
            Some(t) => self.expr(t),
            None if ends => None,
            None => Some(self.of(Ty::Unit)),
        };
        self.env.truncate(n);
        r
    }
    fn pair(&mut self, a: &Expr, b: &Expr) -> Option<usize> {
        let x = self.expr(a);
        // An operator is looked up by the type on its left. Sometimes the right side may stay open
        // for a while; that is too subtle to generate.
        x.into_iter().for_each(|x| self.need_kind(x));
        let y = self.expr(b);
        y.into_iter().for_each(|y| self.need_kind(y));
        if let (Some(x), Some(y)) = (x, y) {
            // Comparing arrays goes through a trait, which may leave both sides open.
            // Text of one kind may stand beside text of the other.
            if self.array(x).or(self.array(y)).is_none() && self.made(x).is_none() && self.made(y).is_none() && !self.textual(x) && !self.textual(y) {
                self.join(x, y);
            }
        }
        x.or(y)
    }
    /// The receiver must be known at the method call, before later uses can constrain it.
    fn receiver(&mut self, a: &Expr) -> Option<usize> {
        let x = self.expr(a)?;
        self.need(x);
        Some(x)
    }
    fn number(&mut self, e: &Expr) {
        self.expect(e, Ty::Usize);
    }
    /// An index, where a range could stand as well.
    fn at(&mut self, i: &Expr) {
        if let Some(i) = self.expr(i) {
            self.need_kind(i);
            self.late.push(i);
        }
    }
    fn method(&mut self, name: &str, args: &[Expr]) -> Option<usize> {
        // `5.to_string()` is fine.
        let of = if name == "to_string" { self.expr(&args[0]).inspect(|x| self.need_kind(*x)) } else { self.receiver(&args[0]) };
        if let Some(x) = of.and_then(|of| self.choice(name, of, args)) {
            return x;
        }
        let item = of.and_then(|t| self.array(t));
        for (i, a) in args[1..].iter().enumerate() {
            let x = self.expr(a);
            let (Some(x), Some(item)) = (x, item) else { continue };
            match (name, i) {
                ("push" | "contains" | "fill", 0) | ("insert" | "resize", 1) => self.join(x, item),
                ("append" | "extend_from_slice" | "copy_from_slice" | "starts_with" | "ends_with", 0) => {
                    if let Some(x) = self.array(x) {
                        self.join(x, item);
                    }
                }
                ("join", _) => {}
                _ => self.is(x, Ty::Usize),
            }
        }
        if let ("concat" | "join", Some(t)) = (name, item) {
            // What comes out depends on the elements.
            self.need(t);
        }
        // Without elements the receiver is text or a scalar.
        let t = match (name, item) {
            ("remove" | "swap_remove", Some(t)) => return Some(t),
            ("to_vec" | "as_slice", Some(_)) => return of,
            ("to_ascii_uppercase" | "to_ascii_lowercase", _) if of.is_some_and(|t| !self.textual(t)) => Ty::Char,
            ("to_string" | "to_owned" | "to_ascii_uppercase" | "to_ascii_lowercase" | "repeat" | "replace" | "concat" | "join", _) => Ty::Str,
            ("as_str" | "trim" | "trim_start" | "trim_end", _) => Ty::Text,
            ("as_bytes", _) => vec_of(Ty::U8),
            ("len_utf8", _) => Ty::Usize,
            ("contains" | "starts_with" | "ends_with", _) => Ty::Bool,
            (n, _) if n.starts_with("is_") => Ty::Bool,
            _ => Ty::Unit,
        };
        Some(self.of(t))
    }
    fn parts(&mut self, parts: &[Part]) {
        for p in parts {
            if let Part::Arg(a, _) = p {
                self.expr(a);
            }
        }
    }
    fn expr(&mut self, e: &Expr) -> Option<usize> {
        match e {
            Expr::Lit { ty, suffix, .. } => {
                let t = self.fresh(suffix.then_some(Known::Is(*ty)));
                if !suffix {
                    self.number[t] = true;
                    self.lits.push((t, *ty));
                }
                Some(t)
            }
            Expr::Char(..) => Some(self.of(Ty::Char)),
            Expr::Text(..) => Some(self.of(Ty::Text)),
            Expr::VecOf { ty, items, typed, .. } if items.is_empty() => {
                let t = if *typed { self.of(*ty) } else { self.fresh(None) };
                if !typed {
                    self.lits.push((t, *ty));
                }
                Some(self.fresh(Some(Known::Array(t))))
            }
            Expr::VecRep(_, a, n) => {
                let t = self.expr(a);
                self.number(n);
                let t = t.unwrap_or_else(|| self.fresh(None));
                Some(self.fresh(Some(Known::Array(t))))
            }
            Expr::Make(name, args) => {
                for a in args {
                    let t = self.expr(a);
                    if let (Some(t), "with_capacity") = (t, *name) {
                        self.is(t, Ty::Usize);
                    }
                }
                Some(self.of(Ty::Str))
            }
            Expr::Format(parts) => {
                self.parts(parts);
                Some(self.of(Ty::Str))
            }
            Expr::Meth(name, args) => self.method(name, args),
            Expr::Sub(a, x, y, _) => {
                let t = self.receiver(a);
                [x, y].into_iter().flatten().for_each(|e| self.number(e));
                t.map(|t| if self.textual(t) { self.of(Ty::Text) } else { t })
            }
            Expr::Bool(_) => Some(self.of(Ty::Bool)),
            Expr::Unit => Some(self.of(Ty::Unit)),
            Expr::Var(v) => {
                let t = self.env.iter().rev().find(|x| x.0 == *v).map(|x| x.1);
                Some(t.unwrap_or_else(|| self.fresh(None)))
            }
            Expr::Const(c) => {
                let t = self.d.consts.get(c).copied();
                Some(self.maybe(t))
            }
            Expr::Known(t, _) => Some(self.of(*t)),
            Expr::Neg(a) | Expr::Not(a) => {
                let x = self.expr(a)?;
                self.need_kind(x);
                Some(x)
            }
            Expr::Deref(a) | Expr::Ref(_, a) => self.expr(a),
            Expr::Clone(a) => {
                let x = self.expr(a)?;
                self.need_kind(x);
                Some(x)
            }
            Expr::Field(a, f) if nth(*f).is_some() => {
                let t = self.receiver(a);
                Some(t.and_then(|t| self.made(t)?.1.get(nth(*f)?).copied()).unwrap_or_else(|| self.fresh(None)))
            }
            Expr::Field(a, f) => {
                self.receiver(a);
                let t = self.d.fields.get(f).copied();
                Some(self.maybe(t))
            }
            Expr::Index(a, i) => {
                let t = self.receiver(a);
                self.at(i);
                Some(t.and_then(|t| self.array(t)).unwrap_or_else(|| self.fresh(None)))
            }
            Expr::Len(a) => {
                self.receiver(a);
                Some(self.of(Ty::Usize))
            }
            Expr::New(s, fields) => {
                for (f, a) in fields {
                    match self.d.fields.get(f).copied() {
                        Some(t) => self.expect(a, t),
                        None => { self.expr(a); }
                    }
                }
                Some(self.of(Ty::S(*s)))
            }
            Expr::Arr(_, items) | Expr::VecOf { items, .. } => {
                let t = self.fresh(None);
                for a in items {
                    if let Some(x) = self.expr(a) {
                        self.join(x, t);
                    }
                }
                Some(self.fresh(Some(Known::Array(t))))
            }
            Expr::Repeat(_, a, _) => {
                let t = self.expr(a)?;
                Some(self.fresh(Some(Known::Array(t))))
            }
            Expr::Bin(Op::AndAnd | Op::OrOr, a, b) => {
                self.expr(a);
                self.expr(b);
                Some(self.of(Ty::Bool))
            }
            Expr::Bin(Op::Shl | Op::Shr, a, b) => {
                let x = self.expr(a);
                x.into_iter().for_each(|x| self.need_kind(x));
                self.expr(b);
                x
            }
            Expr::Bin(op, a, b) => {
                let t = self.pair(a, b);
                if CMP.contains(op) { Some(self.of(Ty::Bool)) } else { t }
            }
            Expr::Wrap(_, a, b) => {
                let x = self.receiver(a);
                if let (Some(y), Some(x)) = (self.expr(b), x) {
                    self.join(x, y);
                }
                x
            }
            Expr::Math(_, a, b) => {
                let t = self.receiver(a);
                if let (Some(b), Some(t)) = (b.as_ref().and_then(|b| self.expr(b)), t) {
                    self.join(t, b);
                }
                t
            }
            Expr::Cast(a, t) => {
                let from = self.lits.len();
                if let Some(x) = self.expr(a) {
                    self.need_kind(x);
                }
                // rustc uses the target type as a hint for a bare literal: `5 as u64` is a u64.
                if t.is_int() || *t == Ty::Char || t.is_float() {
                    let mut hinted = 0;
                    hint(a, &mut hinted, &mut |i, want| {
                        if want != *t && (t.is_float() || !want.is_float()) && self.force.is_none() {
                            self.force = Some(from + i);
                        }
                    });
                }
                Some(self.of(*t))
            }
            Expr::Call(id, args) => {
                let sig = self.d.fns.get(id).cloned();
                for (i, a) in args.iter().enumerate() {
                    let t = self.expr(a);
                    if let (0, Some(t), Some(SELF)) = (i, t, sig.as_ref().and_then(|s| Some(s.0.first()?.v))) {
                        self.need(t);
                    }
                    if let (Some(t), Some(want)) = (t, sig.as_ref().and_then(|s| s.0.get(i))) {
                        if want.ty == Ty::Text {
                            // Several types turn into `&str`, so Tovi does not guess one.
                            self.need(t);
                        }
                        self.is(t, refer(want.ty, want.mode));
                    }
                }
                Some(self.maybe(sig.map(|s| s.1)))
            }
            Expr::Block(b) => self.block(b),
            Expr::Variant { ty: ty @ (Ty::O(_) | Ty::Re(_)), id, parts, typed } => {
                let t = if *typed {
                    self.of(*ty)
                } else {
                    let (k, want) = made(*ty).unwrap();
                    let x: Vec<usize> = want.iter().map(|_| self.fresh(None)).collect();
                    if *id != SOME {
                        let i = (*id == OK) as usize;
                        self.lits.push((x[i], want[i]));
                    }
                    self.make(k, x)
                };
                for (_, a) in parts {
                    if let (Some(x), Some((_, p))) = (self.expr(a), self.made(t)) {
                        self.join(x, p[(*id == ERR) as usize]);
                    }
                }
                Some(t)
            }
            Expr::Variant { ty, parts, .. } => {
                for (f, a) in parts {
                    match self.d.fields.get(f).copied() {
                        Some(t) => self.expect(a, t),
                        None => { self.expr(a); }
                    }
                }
                Some(self.of(*ty))
            }
            Expr::Tuple(all) => {
                let parts = all.iter().map(|a| self.expr(a).unwrap_or_else(|| self.fresh(None))).collect();
                Some(self.make(Kind::Tuple, parts))
            }
            Expr::Match(a, arms) => {
                let t = self.expr(a);
                let t = t.unwrap_or_else(|| self.fresh(None));
                let mut out: Option<usize> = None;
                for x in arms {
                    let n = self.env.len();
                    self.pattern(&x.pat, t);
                    x.guard.iter().for_each(|g| { self.expr(g); });
                    let y = self.expr(&x.body);
                    if let (Some(x), Some(y)) = (out, y) {
                        self.join(y, x);
                    }
                    out = out.or(y);
                    self.env.truncate(n);
                }
                out
            }
            Expr::Let(p, a) => {
                let t = self.expr(a);
                let t = t.unwrap_or_else(|| self.fresh(None));
                self.pattern(p, t);
                Some(self.of(Ty::Bool))
            }
            Expr::Matches(a, p, g) => {
                let n = self.env.len();
                let t = self.expr(a);
                let t = t.unwrap_or_else(|| self.fresh(None));
                self.pattern(p, t);
                g.iter().for_each(|g| { self.expr(g); });
                self.env.truncate(n);
                Some(self.of(Ty::Bool))
            }
            Expr::Try(a) => {
                let t = self.expr(a)?;
                let made = self.made(t);
                if let Some((Kind::Result, x)) = &made {
                    // rustc turns the error into that of the function, whose type says nothing about this one.
                    self.need(x[1]);
                }
                Some(made.map_or_else(|| self.fresh(None), |x| x.1[0]))
            }
            Expr::If(c, t, e) => {
                let n = self.env.len();
                self.expr(c);
                let x = self.block(t);
                self.env.truncate(n);
                match e {
                    None => Some(self.of(Ty::Unit)),
                    Some(e) => {
                        let y = self.expr(e);
                        if let (Some(x), Some(y)) = (x, y) {
                            self.join(x, y);
                        }
                        x.or(y)
                    }
                }
            }
            Expr::Loop(b) => {
                let t = self.fresh(None);
                self.body(b, t);
                Some(t)
            }
            Expr::While(c, b) => {
                let n = self.env.len();
                self.expr(c);
                let t = self.of(Ty::Unit);
                self.body(b, t);
                self.env.truncate(n);
                Some(t)
            }
            Expr::For(v, i, b) => {
                let start = self.env.len();
                let mut first = None;
                let t = match i {
                    Iter::Range(r) => {
                        let t = self.pair(&r.from, &r.to);
                        r.step.iter().for_each(|n| self.number(n));
                        t
                    }
                    Iter::Each(x) => {
                        let t = self.receiver(x).and_then(|x| self.array(x));
                        t.into_iter().for_each(|t| self.need_kind(t));
                        t
                    }
                    Iter::Refs(_, x, n) => {
                        first = *n;
                        self.receiver(x).and_then(|x| self.array(x))
                    }
                    Iter::Text(name, args, n) => {
                        first = *n;
                        self.receiver(&args[0]);
                        for a in &args[1..] {
                            self.expr(a);
                        }
                        Some(self.of(match *name {
                            "chars" | "char_indices" => Ty::Char,
                            "bytes" => Ty::U8,
                            _ => Ty::Text,
                        }))
                    }
                };
                let t = t.unwrap_or_else(|| self.fresh(None));
                if let Some(n) = first {
                    let t = self.of(Ty::Usize);
                    self.env.push((n, t));
                }
                self.env.push((*v, t));
                let t = self.of(Ty::Unit);
                self.body(b, t);
                self.env.truncate(start);
                Some(t)
            }
            Expr::Break(v) => {
                let t = match v {
                    Some(e) => self.expr(e),
                    None => Some(self.of(Ty::Unit)),
                };
                if let (Some(t), Some(&l)) = (t, self.loops.last()) {
                    self.join(t, l);
                }
                None
            }
            Expr::Return(v) => {
                if let Some(e) = v {
                    self.expect(e, self.ret);
                }
                None
            }
            Expr::Continue => None,
            Expr::Panic(m) => {
                self.parts(m);
                None
            }
            Expr::Exit(a) => {
                self.expect(a, Ty::I32);
                None
            }
            Expr::Assign(p, a) => {
                let t = self.expr(p);
                let x = self.expr(a);
                if let (Some(x), Some(t)) = (x, t) {
                    self.join(x, t);
                }
                Some(self.of(Ty::Unit))
            }
            Expr::OpAssign(op, p, a) => {
                if matches!(op, Op::Shl | Op::Shr) {
                    self.expr(p);
                    self.expr(a);
                } else {
                    let x = self.expr(p);
                    // Without a result to wait for, the right side must be known now as well.
                    let y = self.expr(a);
                    [x, y].into_iter().flatten().for_each(|t| self.need_kind(t));
                    if let (Some(x), Some(y)) = (x, y) {
                        self.join(x, y);
                    }
                }
                Some(self.of(Ty::Unit))
            }
            Expr::Print(_, parts) => {
                self.parts(parts);
                Some(self.of(Ty::Unit))
            }
            Expr::Assert(c, m) => {
                self.expr(c);
                self.parts(m);
                Some(self.of(Ty::Unit))
            }
            Expr::AssertCmp(_, a, b, m) => {
                self.pair(a, b);
                self.parts(m);
                Some(self.of(Ty::Unit))
            }
        }
    }
    fn body(&mut self, b: &Block, value: usize) {
        self.loops.push(value);
        self.block(b);
        self.loops.pop();
    }
}

/// Unsuffixed literals that decide the value's type directly, numbered in reading order.
/// `n` counts every unsuffixed literal passed on the way.
fn hint(e: &Expr, n: &mut usize, f: &mut dyn FnMut(usize, Ty)) {
    let skip = |e: &Expr, n: &mut usize| {
        e.clone().walk(&mut |x| *n += open(x).is_some() as usize)
    };
    let block = |b: &Block, n: &mut usize, f: &mut dyn FnMut(usize, Ty)| {
        skip(&Expr::Block(Block { stmts: b.stmts.clone(), tail: None }), n);
        if let Some(t) = &b.tail {
            hint(t, n, f);
        }
    };
    match e {
        Expr::Lit { suffix: false, ty, .. } => {
            f(*n, *ty);
            *n += 1;
        }
        Expr::Neg(a) | Expr::Not(a) => hint(a, n, f),
        Expr::Block(b) => block(b, n, f),
        Expr::If(c, t, e) => {
            skip(c, n);
            block(t, n, f);
            if let Some(e) = e {
                hint(e, n, f);
            }
        }
        Expr::Match(a, arms) => {
            skip(a, n);
            for x in arms {
                x.guard.iter().for_each(|g| skip(g, n));
                hint(&x.body, n, f);
            }
        }
        // `break 5` inside a loop under a cast: treat every literal as hinted.
        Expr::Loop(_) => e.clone().walk(&mut |x| {
            if let Expr::Lit { suffix: false, ty, .. } = x {
                f(*n, *ty);
            }
            *n += open(x).is_some() as usize;
        }),
        other => skip(other, n),
    }
}

#[test]
fn text_iterator_needs_its_receiver_before_the_return_type() {
    // As in seed 417523, the later use of s cannot resolve s.split_whitespace().
    let none = Expr::Variant { ty: option(Ty::Text), id: NONE, parts: vec![], typed: false };
    let init = Expr::Meth("unwrap", vec![none]);
    let words = Iter::Text("split_whitespace", vec![Expr::Var(0)], None);
    let mut body = Block {
        stmts: vec![
            Stmt::Let { v: 0, mutable: false, ty: Ty::Text, typed: false, init: Some(init) },
            Stmt::Expr(Expr::For(1, words, Block::default()), false),
        ],
        tail: Some(Box::new(Expr::Var(0))),
    };
    let d = Decls { fns: HashMap::new(), fields: HashMap::new(), consts: HashMap::new(), variants: HashMap::new() };
    settle(&[], Ty::Text, &mut body, &d);
    let Stmt::Let { init: Some(Expr::Meth(_, args)), .. } = &body.stmts[0] else { unreachable!() };
    assert!(matches!(args[0], Expr::Variant { typed: true, .. }));
}
