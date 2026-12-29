//! Values that patterns take apart, and those they are made of.
//!
//! As in rustc, the arms of a `match` are a chain: each can be reached from the one before,
//! whatever that one looks for. Looking for something reads only those parts that decide it,
//! and binding a name copies, moves or borrows the part it stands for.
use super::*;
use crate::builtin::Arg;
use crate::check::{children, first_part};
use crate::types::Kind as T;

/// A place that a pattern is about, and the type of what is there.
#[derive(Clone)]
struct Spot {
    place: Place,
    ty: Tv,
    /// The place is already what this reference leads to, as the quick walk has it.
    behind: bool,
}

impl Flow<'_, '_, '_> {
    /// A tuple, or a variant with its values.
    pub(super) fn made(&mut self, id: u32, n: Node) -> u32 {
        let (t, at) = (self.c.ty(id), (n.start, n.end));
        let declared = self.tt.as_struct(t).is_some();
        let first = if n.kind == K::Tuple { 0 } else { first_part(self.tt, t, n.c) };
        let base = self.borrows.len();
        for i in 0..n.b {
            let e = self.p.extra[(n.a + i) as usize];
            let want = self.part_type(t, first + i);
            if declared { self.part(e, want); continue }
            // The quick walk does not see what is borrowed for longer than its own expression.
            self.clash |= !self.full && self.node(e).kind != K::Str && self.tt.holds(&self.c.vars, want);
            let region = self.given(e, want);
            self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region, loan: NONE });
        }
        let r = if self.full && !self.dead { self.region(t, NONE) } else { NONE };
        if r != NONE {
            self.event(Event::Def(r));
            self.use_from(base, at);
            for (i, k) in (base..self.borrows.len()).enumerate() { self.flow(self.borrows[k].region, r, self.part_type(t, first + i as u32)) }
        }
        self.borrows.truncate(base);
        r
    }

    pub(super) fn part_type(&self, t: Tv, i: u32) -> Tv {
        let ty = match self.tt.as_struct(t) {
            Some(s) => self.tt.fields_of(s).get(i as usize).map(|f| f.ty),
            None => self.tt.get(t).and_then(|d| self.tt.parts_of(d).get(i as usize).copied()),
        };
        self.c.vars.settle(ty.unwrap_or(ERR))
    }

    /// `x?`: what is not a value is returned.
    pub(super) fn attempt(&mut self, id: u32, n: Node) -> u32 {
        let (from, at) = (self.c.ty(n.a), (n.start, n.end));
        let value = self.value(n.a);
        self.uses(value, at);
        let [value, error] = self.halves.take().filter(|h| h.0 == value).map_or([value; 2], |h| h.1);
        let (back, on) = (self.label(), self.label());
        self.end([back, on]);
        self.place(back);
        let kind = self.tt.parts(from, T::Result).get(1).map_or(ERR, |e| self.c.vars.settle(*e));
        let held = self.tt.references(&self.c.vars, kind);
        let error = if held > 0 { error } else { NONE };
        // The error is the last part of the result.
        if held > 0 && held <= self.c.each.len() && !self.dead {
            let from = self.common(kind, &self.c.each[self.c.each.len() - held..]);
            self.l.goal(error, Goal::Part(from), at);
        }
        self.leave(error, at);
        self.place(on);
        let t = self.c.ty(id);
        if !self.full || self.dead { return NONE }
        let r = self.region(t, NONE);
        if r != NONE { self.hand_over(value, r, t, at) }
        r
    }

    /// A method of an `Option` or `Result`, or `clone` of one or of a tuple.
    pub(super) fn holder_method(&mut self, id: u32, n: Node) -> u32 {
        let (t, result, at) = (self.behind_type(self.c.ty(n.a)), self.c.ty(id), self.span(n.a));
        let m = &METHODS[n.op as usize];
        // The quick walk does not see what is borrowed for longer than its own expression.
        self.clash |= !self.full && [t, result].iter().any(|t| self.tt.holds(&self.c.vars, *t));
        let base = self.borrows.len();
        let (mut place, mut from) = (None, NONE);
        if m.takes == Takes::Value {
            if self.is_ref(n.a) {
                let p = self.behind(n.a, false);
                if self.tt.is_copy(&self.c.vars, t) { from = self.copy(&p, t, at) } else {
                    let m = "this method takes `self` by value, which would move it out of a reference; use `.as_ref()`, `.as_mut()` or `.take()` first";
                    self.diags.push(diag("move-out-of-reference", at.0, at.1, m.into()));
                }
            } else { from = self.value(n.a) }
            self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region: from, loan: NONE });
        } else {
            let p = self.behind(n.a, m.takes == Takes::Change);
            self.borrow(p.clone(), if m.takes == Takes::Look { Kind::Shared } else if p.exclusive { Kind::Mut } else { Kind::Waiting }, at);
            place = Some(p);
        }
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            let want = match m.args.get(i as usize) { Some(Arg::Text) => REF_STR, Some(Arg::Elem) => self.part_type(t, 0), Some(Arg::Same) => t, _ => ERR };
            let region = self.given(a, want);
            self.borrows.push(Borrow { place: Place::new(NONE, vec![]), kind: Kind::Shared, region, loan: NONE });
            // It stays in the place itself.
            if let Some(p) = &place && region != NONE && !self.dead { self.put(p, self.span(a), region, t) }
        }
        let r = if self.full && !self.dead { self.region(result, NONE) } else { NONE };
        if r != NONE {
            match &place {
                // References to what is in the place.
                Some(p) if matches!(m.gives, Gives::Refs | Gives::Derefs | Gives::ElemMut) => {
                    self.l.flow(self.borrows[base].region, r);
                    self.inner_loans(p, m.takes != Takes::Look, at, r);
                }
                // What was in it.
                Some(p) => self.flow(self.held(p, t), r, result),
                None => for k in base..self.borrows.len() {
                    // The message of an `expect` is no part of it.
                    if k > base && m.args.first() == Some(&Arg::Text) { break }
                    let from = self.borrows[k].region;
                    // `&&str` turns into `&str`.
                    let inner = m.gives == Gives::Owned && from != NONE && self.l.pair[from as usize];
                    self.flow(from + inner as u32, r, result);
                },
            }
        }
        self.lasting_texts(r, result, self.span(id));
        self.release(base, r, self.span(id));
        r
    }

    // -------------------------------------------- Patterns

    /// The value that patterns are about. A place is not used by this alone.
    fn subject(&mut self, id: u32) -> Spot {
        let ty = self.c.ty(id);
        let place = self.find(id, false);
        // It must have got a value at some time.
        if self.c.decls.get(place.root as usize).is_some_and(|d| !d.init) { self.need(&place, self.span(id)) }
        Spot { place, ty, behind: !self.full && self.tt.is_ref(ty) && !self.is_place(id) }
    }
    /// What `refs` references lead to.
    fn follow(&self, s: &Spot, refs: u32) -> Spot {
        let mut s = s.clone();
        for _ in 0..refs {
            if !std::mem::replace(&mut s.behind, false) {
                s.place.via = self.held(&s.place, s.ty);
                s.place.steps.push(DEREF);
            }
            s.place.shared |= self.tt.kind(s.ty) == Some(T::Ref);
            s.ty = self.behind_type(s.ty);
        }
        s
    }
    fn inside(&self, s: &Spot, i: u32) -> Spot {
        let mut place = s.place.clone();
        place.steps.push(i);
        place.still |= s.ty < DEF;
        Spot { place, ty: self.part_type(s.ty, i), behind: false }
    }
    /// Read what decides whether the pattern fits.
    fn test(&mut self, id: u32, s: &Spot) {
        if self.dead { return }
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => {}
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.test(sub, s) } }
            P::Value | P::Range => self.read(&self.follow(s, refs), (p.start, p.end)),
            P::Ref => self.test(p.a, &self.follow(s, refs)),
            P::Or => for i in 0..p.b { self.test(self.p.extra[(p.a + i) as usize], s) },
            P::Tuple | P::Variant | P::Struct => {
                let s = self.follow(s, refs);
                if p.kind != P::Tuple && p.c != NONE { self.read(&s, (p.start, p.end)) }
                for (i, q) in children(self.p, self.tt, &p, s.ty) { self.test(q, &self.inside(&s, i)) }
            }
        }
    }
    fn read(&mut self, s: &Spot, at: (u32, u32)) {
        self.need(&s.place, at);
        self.access(Access::Read, &s.place, at);
        self.touch(&s.place, at);
    }

    /// The variables that a pattern binds.
    fn names(&self, id: u32, out: &mut Vec<u32>) {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => { out.push(p.b); let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.names(sub, out) } }
            P::Ref => self.names(p.a, out),
            P::Or | P::Struct | P::Tuple | P::Variant => for i in 0..p.b { self.names(self.p.extra[(p.a + first + i * step) as usize], out) },
            _ => {}
        }
    }
    /// Give the names in a pattern that fits their values. `look`: only for the condition of an
    /// arm, for which everything stays where it is.
    fn bind(&mut self, id: u32, s: &Spot, look: bool) {
        if self.dead { return }
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path | P::Value | P::Range => {}
            P::Ref => self.bind(p.a, &self.follow(s, refs), look),
            P::Or if { let mut names = vec![]; self.names(id, &mut names); !names.is_empty() } => {
                let join = self.label();
                let base = self.scope.len();
                let mut names = vec![];
                for i in 0..p.b {
                    let (this, other) = (self.label(), self.label());
                    self.end([this, if i + 1 < p.b { other } else { NONE }]);
                    self.place(this);
                    self.scope.truncate(base);
                    self.bind(self.p.extra[(p.a + i) as usize], s, look);
                    if i == 0 { names = self.scope[base..].to_vec() }
                    self.jump(join);
                    self.place(other);
                }
                self.scope.truncate(base);
                self.scope.extend(names);
                self.place(join);
            }
            P::Or => {}
            P::Tuple | P::Variant | P::Struct => {
                let s = self.follow(s, refs);
                for (i, q) in children(self.p, self.tt, &p, s.ty) { self.bind(q, &self.inside(&s, i), look) }
            }
            P::Bind => {
                let sub = self.p.extra[p.a as usize + 3];
                // What is copied out of it comes before the whole is moved.
                if sub != NONE { self.bind(sub, s, look) }
                self.bind_name(&p, s, look);
            }
        }
    }
    fn bind_name(&mut self, p: &Pat, s: &Spot, look: bool) {
        let (d, at) = (p.b, (p.start, p.end));
        let to = if self.full { self.regions[d as usize] } else { NONE };
        if p.flags & (BY_REFERENCE | IMPLICIT) != 0 {
            let change = !look && self.tt.kind(self.c.vars.settle(self.c.decls[d as usize].ty)) == Some(T::RefMut);
            self.need(&s.place, at);
            if change { self.writable(&s.place, at) }
            self.access(if change { Access::Borrow } else { Access::Read }, &s.place, at);
            if to != NONE { self.lend(&s.place, if change { Kind::Mut } else { Kind::Shared }, at, to); } else { self.clash = true }
        } else {
            let r = if look { self.copy(&s.place, s.ty, at) } else { self.take_at(&s.place, s.ty, at, false) };
            self.hand_over(r, to, s.ty, at);
        }
        let path = self.path_of[d as usize];
        if path != NONE { self.event(Event::Set(path)) }
        if self.full { self.scope.push(d) }
    }

    pub(super) fn match_expr(&mut self, id: u32, n: Node) -> u32 {
        let t = self.c.ty(id);
        let value = if self.full { self.region(t, NONE) } else { NONE };
        let s = self.subject(n.a);
        let join = self.label();
        for i in 0..n.c {
            let [p, guard, body] = [0, 1, 2].map(|k| self.p.extra[(n.b + 3 * i + k) as usize]);
            let base = self.scope.len();
            self.test(p, &s);
            let (arm, next) = (self.label(), self.label());
            self.end([arm, next]);
            self.place(arm);
            let mut all = vec![];
            let mut more = vec![];
            if guard != NONE {
                let held = self.borrows.len();
                let at = self.span(guard);
                // Nor may what the patterns look at be changed.
                let place = s.place.clone();
                self.borrow(place, Kind::Shared, self.span(n.a));
                self.bind(p, &s, true);
                let mut names = vec![];
                self.names(p, &mut names);
                let outer = std::mem::replace(&mut self.guarded, names);
                let names = self.scope.len();
                let (yes, no) = (self.label(), self.label());
                self.condition(guard, yes, no);
                self.guarded = outer;
                all = self.scope[base..].to_vec();
                more = self.scope.split_off(names);
                self.place(no);
                self.use_from(held, at);
                self.jump(next);
                self.place(yes);
                self.use_from(held, at);
                self.borrows.truncate(held);
                self.unwind(base);
            }
            self.bind(p, &s, false);
            self.scope.append(&mut more);
            self.one_of(body, value, t);
            self.unwind(base);
            self.jump(join);
            self.place(next);
            if guard != NONE {
                self.scope.append(&mut all);
                self.unwind(base);
            }
        }
        // One of them fits.
        self.end([NONE; 2]);
        self.place(join);
        value
    }

    /// `let p = x` as a condition.
    pub(super) fn fits(&mut self, n: Node, yes: u32, no: u32) {
        let s = self.subject(n.b);
        self.test(n.a, &s);
        let bind = self.label();
        self.end([bind, no]);
        self.place(bind);
        self.bind(n.a, &s, false);
        self.jump(yes);
    }

    /// `let p = x;`
    pub(super) fn unpack(&mut self, id: u32) {
        let n = self.node(id);
        let base = self.scope.len();
        let outer = std::mem::take(&mut self.lasting);
        let [p, ty] = [0, 1].map(|k| self.p.extra[(n.a + k) as usize]);
        let s = self.subject(n.b);
        if n.flags & HELD != 0 && s.place.root != NONE && let Some(i) = self.scope.iter().rposition(|r| *r == s.place.root) && i >= base {
            self.lasting.push(self.scope.remove(i));
        }
        if self.full && n.op == BIG_TY && self.p.types[ty as usize].0.has_static() { self.l.goal(s.place.value, crate::flow::Goal::Static, self.span(n.b)) }
        self.test(p, &s);
        if n.c != NONE {
            let (fits, other) = (self.label(), self.label());
            self.end([fits, other]);
            self.place(other);
            let inner = self.scope.len();
            self.value(n.c);
            self.unwind(inner);
            self.end([NONE; 2]);
            self.place(fits);
        }
        let from = self.scope.len();
        self.bind(p, &s, false);
        let names = self.scope.split_off(from);
        self.keep_lasting(base, outer);
        self.scope.extend(names);
    }
}
