//! The part of the generator for references that live longer than one call: in variables and in
//! results. It keeps the rule of docs/DESIGN.md: a variable borrows all that any assignment to
//! it may borrow, for as long as it is used. Which of them it will get is decided when it is declared.
//!
//! When something else needs a borrowed place, the variable that borrows it may come to its end:
//! from there on it counts as moved.
use super::*;

/// How long a reference must live.
#[derive(Clone, Copy)]
pub enum Limit {
    /// After the block whose variables start here.
    Block(usize),
    /// After the function.
    Return,
}

/// Whether a reference of this kind can be made from a place of type `of`.
fn fits(of: Ty, t: Ty, mode: Mode) -> bool {
    match mode {
        Mode::Slice | Mode::SliceMut => of.item() == Some(t),
        Mode::Str => of.textual(),
        _ => of == t,
    }
}
fn wanted(mode: Mode) -> Use {
    if mode.writes() { Use::BorrowMut } else { Use::Read }
}

/// A kind of reference to a place of this type.
fn kind(r: &mut Rng, of: Ty, writes: bool) -> (Ty, Mode) {
    if of.textual() && (of == Ty::Text || r.chance(50) && !writes) {
        return (Ty::Text, Mode::Str);
    }
    match of.item() {
        Some(e) if r.chance(55) => (e, if writes { Mode::SliceMut } else { Mode::Slice }),
        _ => (of, if writes { Mode::Mut } else { Mode::Ref }),
    }
}

/// Everything inside a value of this type, as deep as `Gen::parts` looks.
fn parts(p: &Prog, t: Ty, deep: usize, out: &mut Vec<Ty>) {
    if t == Ty::Unit || deep > 4 {
        return;
    }
    out.push(t);
    match t {
        Ty::S(s) => p.get(s).map_or(&[][..], |s| &s.fields).iter().for_each(|f| parts(p, f.ty, deep + 1, out)),
        Ty::T(t) => t.iter().for_each(|t| parts(p, *t, deep + 1, out)),
        t => t.item().iter().for_each(|e| parts(p, *e, deep + 1, out)),
    }
}

/// A result that borrows from some of the parameters, which are marked.
pub fn result(r: &mut Rng, p: &Prog, params: &mut [Param]) -> Option<Ty> {
    let from: Vec<usize> = (0..params.len()).filter(|&i| params[i].mode != Mode::Val).collect();
    if from.is_empty() {
        return None;
    }
    let first = *r.pick(&from);
    let inside = |x: &Param| {
        let mut all = vec![];
        parts(p, x.ty, 0, &mut all);
        all
    };
    let mut writes = params[first].mode.writes() && r.chance(65);
    let all = inside(&params[first]);
    let (t, mode) = match params[first].mode {
        Mode::Slice | Mode::SliceMut if r.chance(40) => (params[first].ty, if writes { Mode::SliceMut } else { Mode::Slice }),
        _ if all.is_empty() => return None,
        _ => {
            let of = *r.pick(&all);
            kind(r, of, writes && !of.refers())
        }
    };
    writes &= mode.writes();
    for i in from {
        let x = &params[i];
        let has = x.mode.slice() && mode.slice() && x.ty == t || inside(x).iter().any(|of| fits(*of, t, mode));
        params[i].tied = i == first || has && (!writes || x.mode.writes()) && r.chance(60);
    }
    Some(refer(t, mode))
}

impl Gen<'_> {
    /// Whether a variable has been moved away as a whole, or has come to its end.
    pub(super) fn gone(&self, i: usize) -> bool {
        self.moved.iter().any(|m| m.0 == i && m.1.is_empty())
    }
    /// Variables still in use whose borrows are in the way of this use.
    pub(super) fn borrowers<'a>(&'a self, at: &'a Path, how: Use) -> impl Iterator<Item = usize> + 'a {
        let holds = move |i: usize| self.scope[i].loans.iter().any(|(p, m)| (*m || how != Use::Read) && overlap(p, at));
        (0..self.scope.len()).filter(move |&i| holds(i) && !self.gone(i))
    }
    /// Whether nothing needs this variable any more: not what is being written, nor the next round.
    pub(super) fn may_end(&self, i: usize) -> bool {
        i >= self.inside && i >= self.barrier && !self.held.contains(&self.scope[i].v) && !self.locks.iter().any(|l| l.0.0 == i)
    }
    pub(super) fn end_borrowers(&mut self, at: &Path, how: Use) {
        let all: Vec<usize> = self.borrowers(at, how).collect();
        self.moved.extend(all.into_iter().map(|i| (i, vec![])));
    }
    /// A borrow that stays while the rest of the expression is written.
    pub(super) fn hold(&mut self, at: &Path, m: bool) {
        self.locks.push((at.clone(), m));
        self.locks.extend_from_slice(&self.scope[at.0].loans);
    }
    pub(super) fn declare_kept(&mut self, v: Var, ty: Ty, mutable: bool, loans: Vec<(Path, bool)>) {
        let (ty, mode) = ty.split();
        let out = self.loops.is_empty() && mode != Mode::Val && self.may_return(&loans);
        self.scope.push(Local { v, ty, mutable, mode, loans, temp: false, out });
    }
    /// Decide whether something with these borrows may be returned.
    pub(super) fn may_return(&mut self, loans: &[(Path, bool)]) -> bool {
        let shared = matches!(self.ret, Ty::R((_, mode)) if !mode.writes()) && loans.iter().all(|l| !l.1);
        let out = shared && self.r.chance(50);
        if out {
            self.forever.extend(loans.iter().filter(|l| self.tied.contains(&l.0.0)).cloned());
        }
        out
    }
    /// What is left of these borrows for someone who only sees what lives long enough, or `None`
    /// if that would be a mistake.
    pub(super) fn outlive(&self, loans: Vec<(Path, bool)>, limit: Limit) -> Option<Vec<(Path, bool)>> {
        let mut out: Vec<(Path, bool)> = vec![];
        for l in loans {
            let i = l.0.0;
            let x = &self.scope[i];
            // What a reference borrows is in the list as well, unless it is a parameter.
            let passed = x.mode != Mode::Val && !x.temp;
            let (stays, fine) = match limit {
                Limit::Block(n) => {
                    // Once the block ends we lose the name of the reborrow. Do not let
                    // a later return bypass the check on that name (seed 695022).
                    let tied = x.loans.iter().any(|l| self.tied.contains(&l.0.0));
                    (i < n, passed && (!tied || x.out))
                }
                Limit::Return => (self.tied.contains(&i), passed && x.out),
            };
            if !stays && !fine {
                return None;
            }
            if stays && !out.contains(&l) {
                out.push(l);
            }
        }
        Some(out)
    }

    /// Is something given back in one of two ways that a `&mut` from before them borrows, and which the other one borrows itself?
    /// If it is returned, rustc keeps that `&mut` on both ways: `let r = &mut *x; if c { r } else { &mut *x }`.
    fn crosses(&self, one: &[(Path, bool)], other: &[(Path, bool)]) -> bool {
        one.iter().any(|(r, _)| !other.iter().any(|(o, _)| o.0 == r.0) && self.scope[r.0].loans.iter().any(|(p, m)| *m && other.iter().any(|(q, _)| overlap(p, q))))
    }
    /// A reference of exactly this type. What it borrows is left in `locks`.
    fn reference(&mut self, t: Ty, mode: Mode, d: u32) -> Expr {
        let ty = refer(t, mode);
        match self.r.weighted(&[60, if d > 0 { 22 } else { 0 }, if d > 0 { 8 } else { 0 }, if d > 0 { 12 } else { 0 }, if d > 0 { 12 } else { 0 }]) {
            1 => {
                let c = self.expr(Ty::Bool, d - 1);
                let n = self.locks.len();
                let arm = |g: &mut Self| {
                    let e = g.inner(t, mode, d - 1);
                    (e, g.locks.split_off(n))
                };
                let ((x, k), (y, l)) = self.either(arm, arm);
                // What is returned through a `ref mut` stays borrowed on the other way too.
                let meets = |a: &[(Path, bool)], b: &[(Path, bool)]| a.iter().any(|(p, m)| *m && b.iter().any(|(q, n)| !n && overlap(p, q)));
                if matches!(self.ret, Ty::R(_)) && (meets(&k, &l) || meets(&l, &k) || self.crosses(&k, &l) || self.crosses(&l, &k)) {
                    self.lost = true;
                }
                self.locks.extend(k.into_iter().chain(l));
                return Expr::If(b(c), x, Some(b(Expr::Block(y))));
            }
            2 => return Expr::Block(self.inner(t, mode, d - 1)),
            3 => {
                if let Some(e) = self.call(ty, d) {
                    return e;
                }
            }
            4 => {
                let (start, from) = (self.locks.len(), self.scope.len());
                if let Some((e, of, l)) = self.subject(d - 1, true, &|_, _| true) {
                    self.locks.truncate(start);
                    if let Ty::R(_) = self.ret {
                        // It may be returned, and is then borrowed in all arms.
                        self.locks.extend_from_slice(&l.loans);
                    }
                    let n = self.locks.len();
                    let mut all: Vec<Vec<(Path, bool)>> = vec![];
                    let arms = self.arms(&l, of, d - 1, &mut |g, _| {
                        let x = g.inner(t, mode, d - 1);
                        let loans = g.locks.split_off(n);
                        match g.outlive(loans, Limit::Block(from)) {
                            Some(l) => all.push(l),
                            None => g.lost = true,
                        }
                        Expr::Block(x)
                    });
                    self.locks.truncate(start);
                    if matches!(self.ret, Ty::R(_)) && all.iter().any(|x| all.iter().any(|y| self.crosses(x, y))) {
                        self.lost = true;
                    }
                    self.locks.extend(all.into_iter().flatten());
                    return Expr::Match(b(e), arms);
                }
            }
            _ => {}
        }
        if mode == Mode::Str { self.look(false, d) } else { self.arg(&Param { v: 0, ty: t, mutable: false, mode, tied: false }, d) }
    }
    /// The same at the end of a block.
    fn inner(&mut self, t: Ty, mode: Mode, d: u32) -> Block {
        self.nested(|g| {
            let (n, from, mut stmts) = (g.locks.len(), g.scope.len(), vec![]);
            if g.r.chance(35) {
                g.stmt(d, &mut stmts);
            }
            let e = g.reference(t, mode, d);
            let loans = g.locks.split_off(n);
            match g.outlive(loans, Limit::Block(from)) {
                Some(l) => g.locks.extend(l),
                None => g.lost = true,
            }
            Block { stmts, tail: Some(b(e)) }
        })
    }
    /// Write something that is kept. `None` if nothing suitable was found.
    pub(super) fn kept(&mut self, f: impl FnOnce(&mut Self) -> Expr) -> Option<(Expr, Vec<(Path, bool)>)> {
        let old = (std::mem::replace(&mut self.keep, true), std::mem::replace(&mut self.exact, true), std::mem::take(&mut self.lost));
        let n = self.locks.len();
        let e = f(self);
        let loans = self.locks.split_off(n);
        let lost = self.lost;
        (self.keep, self.exact, self.lost) = old;
        (!lost).then_some((e, loans))
    }
    /// A plain borrow of one of the places `ok` likes.
    fn direct(&mut self, t: Ty, mode: Mode, ends: bool, ok: &dyn Fn(&Path) -> bool) -> Option<Expr> {
        let (how, m) = (wanted(mode), mode.writes());
        let mut c = self.spots_if(how, ends, &|of| fits(of, t, mode));
        c.retain(|s| ok(&s.at));
        // References that are such a thing themselves.
        let names: Vec<usize> = self
            .visible()
            .into_iter()
            .filter(|&i| {
                let l = &self.scope[i];
                let same = match mode {
                    Mode::Slice => l.mode.slice() && l.ty == t,
                    Mode::SliceMut => l.mode == mode && l.ty == t,
                    _ => mode == Mode::Str && l.mode == mode,
                };
                let at = (i, vec![]);
                same && ok(&at) && self.allowed_if(&at, how, ends)
            })
            .collect();
        let n = names.len() + c.len();
        if n == 0 {
            return None;
        }
        let k = self.r.below(n);
        let (e, of) = if k < names.len() {
            let at = (names[k], vec![]);
            self.end_borrowers(&at, how);
            self.hold(&at, m);
            (Expr::Var(self.scope[names[k]].v), if mode == Mode::Str { Ty::Text } else { vec_of(t) })
        } else {
            let s = c.swap_remove(k - names.len());
            let e = self.place(&s, 1);
            self.hold(&s.at, m);
            (e, s.ty)
        };
        Some(match mode {
            Mode::Str if of == Ty::Text && self.r.chance(60) => e,
            Mode::Str if of == Ty::Str && self.r.chance(40) => Expr::Meth("as_str", vec![e]),
            Mode::Str if self.r.chance(35) => Expr::Meth(*self.r.pick(&["trim", "trim_start", "trim_end"]), vec![e]),
            Mode::Str | Mode::Slice | Mode::SliceMut => Expr::Ref(m, b(self.cut(e, m, 1))),
            _ => Expr::Ref(m, b(e)),
        })
    }

    /// `let r = &x;` and its relatives.
    pub(super) fn keep_one(&mut self, d: u32, out: &mut Vec<Stmt>) {
        let writes = self.r.chance(50);
        let how = if writes { Use::BorrowMut } else { Use::Read };
        let Some(of) = self.choose(how, &|t| t != Ty::Unit && !(writes && t.refers())) else { return };
        let (t, mode) = kind(self.r, of.ty, writes);
        let ty = refer(t, mode);
        let m = mode.writes();
        let mut typed = self.r.chance(35);
        let temp;
        let movable: Vec<usize> = self
            .visible()
            .into_iter()
            .filter(|&i| {
                let l = &self.scope[i];
                l.mode.writes() && !self.tied.contains(&i) && i >= self.inside && i >= self.barrier && !self.held.contains(&l.v) && self.allowed(&(i, vec![]), Use::BorrowMut)
            })
            .collect();
        let (e, mut loans, ty) = if self.r.chance(10) && !movable.is_empty() {
            // The variable itself moves, unless the type is written: then it is borrowed again.
            let i = *self.r.pick(&movable);
            let l = self.scope[i].clone();
            let mut loans = l.loans;
            loans.push(((i, vec![]), true));
            temp = l.temp;
            if !typed {
                self.moved.push((i, vec![]));
            }
            (Expr::Var(l.v), loans, refer(l.ty, l.mode))
        } else if matches!(mode, Mode::Ref | Mode::Mut) && self.r.chance(12) {
            // Such a value lives as long as the variable.
            temp = true;
            (Expr::Ref(m, b(self.temporary(t, d))), vec![], ty)
        } else {
            self.fixed = false;
            match self.kept(|g| g.reference(t, mode, d)) {
                Some((e, loans)) => {
                    temp = self.fixed;
                    (e, loans, ty)
                }
                None => return,
            }
        };
        let mutable = self.r.chance(35);
        for _ in 0..if mutable && !temp { 2 } else { 0 } {
            // It may later refer to these.
            let mut c = self.spots(how, &|of| fits(of, t, mode));
            c.retain(|s| s.lens.is_empty());
            if ty == refer(t, mode) && !c.is_empty() {
                let at = c.swap_remove(self.r.below(c.len())).at;
                loans.extend_from_slice(&self.scope[at.0].loans);
                loans.push((at, m));
            }
        }
        let v = self.name();
        let mut init = Some(e);
        if let (Some(Expr::If(_, x, Some(y))), true) = (&mut init, self.r.chance(30)) {
            // `let r; if c { r = a; } else { r = b; }`
            let late = 62 + self.r.below(30) as Var;
            if let Expr::Block(y) = &mut **y && x.tail.is_some() && y.tail.is_some() && !names(x, late) && !names(y, late) && self.scope.iter().all(|l| l.v != late) {
                for z in [x, y] {
                    let tail = z.tail.take().unwrap();
                    z.stmts.push(Stmt::Expr(Expr::Assign(b(Expr::Var(late)), tail), true));
                }
                out.push(Stmt::Let { v: late, mutable, ty, typed, init: None });
                out.push(Stmt::Expr(init.take().unwrap(), false));
                self.declare_kept(late, ty, mutable, loans);
                self.scope.last_mut().unwrap().temp = temp;
                return;
            }
        }
        typed |= mode == Mode::Str && self.r.chance(20);
        out.push(Stmt::Let { v, mutable, ty, typed, init });
        self.declare_kept(v, ty, mutable, loans);
        self.scope.last_mut().unwrap().temp = temp;
    }

    /// Make a variable refer to something else.
    pub(super) fn turn(&mut self, d: u32) -> Option<Expr> {
        let c: Vec<usize> = self
            .visible()
            .into_iter()
            .filter(|&i| {
                let (l, at) = (&self.scope[i], (i, vec![]));
                l.mode != Mode::Val && l.mutable && i >= self.barrier && !self.held.contains(&l.v) && self.borrowers(&at, Use::Write).next().is_none() && !self.locks.iter().any(|x| x.0.0 == i)
            })
            .collect();
        if c.is_empty() {
            return None;
        }
        let i = *self.r.pick(&c);
        let l = self.scope[i].clone();
        let name = Expr::Var(l.v);
        if matches!(l.mode, Mode::Slice | Mode::Str) && !self.gone(i) && self.r.chance(50) {
            // The next piece of itself.
            let more = bin(Op::Gt, Expr::Len(b(name.clone())), num(0, Ty::Usize));
            let rest = Expr::Sub(b(name.clone()), Some(b(num(1, Ty::Usize))), None, false);
            return Some(Expr::If(b(more), Block::stmt(Expr::Assign(b(name), b(Expr::Ref(false, b(rest))))), None));
        }
        // Its old value is not needed any more, and may not be: the same place may be borrowed again.
        let moved = self.moved.clone();
        self.moved.push((i, vec![]));
        let n = self.locks.len();
        let near = |at: &Path| l.loans.iter().any(|(p, m)| p.0 == at.0 && at.1.starts_with(&p.1) && (*m || !l.mode.writes()));
        let e = self.direct(l.ty, l.mode, false, &near);
        self.locks.truncate(n);
        let e = match e {
            Some(e) => e,
            None if l.mode == Mode::Str => self.expr(Ty::Text, d.min(1)),
            None if l.mode == Mode::Ref && !l.out && !self.tied.contains(&i) && !l.ty.big() && l.ty != Ty::Text => Expr::Ref(false, b(literal(self.r, l.ty))),
            None => {
                self.moved = moved;
                return None;
            }
        };
        self.moved.retain(|m| m.0 != i);
        Some(Expr::Assign(b(name), b(e)))
    }

    /// Write through a returned reference: `*f(&mut x) = 5;`
    pub(super) fn through(&mut self, d: u32) -> Option<Expr> {
        let c: Vec<&Func> = self.fns.iter().filter(|f| f.ret.split().1.writes()).collect();
        if c.is_empty() {
            return None;
        }
        let f = *self.r.pick(&c);
        let (mut ty, mode) = f.ret.split();
        let mut way = vec![];
        if mode.slice() {
            way.push(Step::Item);
        }
        while let (Ty::S(s), true) = (ty, self.r.chance(60)) {
            let Some(x) = self.p.get(s).filter(|s| !s.fields.is_empty()) else { break };
            let x = self.r.pick(&x.fields);
            way.push(Step::Field(x.id));
            ty = x.ty;
        }
        let v = self.expr(ty, d);
        let count = f.counter().map(|i| num(self.r.below(6) as u128, f.params[i].ty));
        let mut e = Expr::Deref(b(self.briefly(|g| g.apply(f, count, d))));
        for s in way {
            e = match s {
                Step::Item => Expr::Index(b(e), b(num(0, Ty::Usize))),
                Step::Field(f) => Expr::Field(b(e), f),
            };
        }
        Some(if ty.is_int() && self.r.chance(50) { Expr::OpAssign(Op::Xor, b(e), b(v)) } else { Expr::Assign(b(e), b(v)) })
    }

    /// What a function that returns a reference gives back.
    pub(super) fn returned(&mut self, d: u32) -> Option<Expr> {
        let (t, mode) = self.ret.split();
        // Nothing comes after it, so every other borrow may end.
        let moved = self.moved.clone();
        let old = (std::mem::take(&mut self.inside), std::mem::take(&mut self.barrier), self.refill.take());
        let loops = std::mem::take(&mut self.loops);
        let mut out = None;
        for _ in 0..if self.r.chance(50) { 4 } else { 0 } {
            self.fixed = false;
            if let Some((e, loans)) = self.kept(|g| g.reference(t, mode, d)) {
                if !self.fixed && self.outlive(loans, Limit::Return).is_some() {
                    out = Some(e);
                    break;
                }
            }
            self.moved = moved.clone();
        }
        let out = out.or_else(|| {
            let tied = self.tied.clone();
            self.kept(|g| g.direct(t, mode, true, &|at| tied.contains(&at.0)).unwrap_or_else(|| {
                g.lost = true;
                Expr::Unit
            }))
            .map(|x| x.0)
        });
        self.moved = moved;
        (self.inside, self.barrier, self.refill) = old;
        self.loops = loops;
        out
    }
    /// The last value of the function.
    pub(super) fn result(&mut self, d: u32) -> Expr {
        match self.ret {
            Ty::R((t, mode)) => {
                let changed = if mode.writes() && self.r.chance(35) {
                    (self.inside, self.barrier) = (0, 0);
                    self.changed(*t, *mode, d)
                } else {
                    None
                };
                // An edit may have changed the type of the only field it could refer to.
                changed.or_else(|| self.returned(d)).unwrap_or(Expr::Panic(vec![]))
            }
            ty => self.expr(ty, d),
        }
    }
    /// The same for `&mut`: borrow a part, change it, and give it back.
    fn changed(&mut self, t: Ty, mode: Mode, d: u32) -> Option<Expr> {
        let tied = self.tied.clone();
        self.nested(|g| {
            let n = g.locks.len();
            let e = g.direct(t, mode, true, &|at| tied.contains(&at.0))?;
            let loans = g.locks.split_off(n);
            let v = g.name();
            let mut stmts = vec![Stmt::Let { v, mutable: false, ty: refer(t, mode), typed: g.r.chance(40), init: Some(e) }];
            g.declare_kept(v, refer(t, mode), false, loans);
            let i = g.scope.len() - 1;
            for _ in 0..1 + g.r.below(2) {
                let c = g.spots(Use::Write, &|t| t.is_int() || !t.big() && t != Ty::Unit);
                if let Some(s) = c.into_iter().find(|s| s.at.0 == i) {
                    // It is still needed, so nothing may end it.
                    g.locks.push(((i, vec![]), false));
                    let x = g.expr(s.ty, d.min(1));
                    g.locks.truncate(n);
                    if g.allowed(&s.at, Use::Write) {
                        let p = g.place(&s, 0);
                        stmts.push(Stmt::Expr(Expr::Assign(b(p), b(x)), true));
                    }
                }
            }
            Some(Expr::Block(Block { stmts, tail: Some(b(Expr::Var(v))) }))
        })
    }
}

/// Whether a block declares this name.
fn names(x: &Block, v: Var) -> bool {
    let mut found = false;
    x.clone().blocks(&mut |x| found |= x.stmts.iter().any(|s| matches!(s, Stmt::Let { v: w, .. } if *w == v)));
    found
}
