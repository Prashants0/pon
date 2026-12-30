//! Values that patterns take apart, and those they are made of.
//!
//! As in rustc, the arms of a `match` are a chain: each can be reached from the one before,
//! whatever that one looks for. Looking for something reads only those parts that decide it,
//! and binding a name copies, moves or borrows the part it stands for.
use super::*;
use crate::check::children;
use crate::types::Kind as T;

/// See `Flow::seen`.
const SWITCH: u32 = NONE - 1;

/// A place that a pattern is about.
#[derive(Clone)]
struct Spot {
    place: Place,
    /// The place is already what this reference leads to, as the quick walk has it.
    behind: bool,
}

type GuardPlaces = Vec<(Place, (u32, u32))>;
/// What a pattern is bound for.
enum For<'a> {
    Arm,
    /// The guard, which only looks at it. Gets the places that must stay as they are for that.
    Guard(&'a mut GuardPlaces),
    /// The arms after a guard that says no: the references were made before it.
    Next,
}
impl For<'_> {
    fn again(&mut self) -> For<'_> { match self { For::Arm => For::Arm, For::Guard(g) => For::Guard(g), For::Next => For::Next } }
}

impl Flow<'_, '_, '_> {
    pub(super) fn part_type(&self, t: Tv, i: u32) -> Tv {
        let ty = match self.tt.as_struct(t) {
            None if let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, T::Array | T::Slice)) => Some(if i < MIDDLE { d.elem } else if i < SPAN { t } else { ERR }),
            Some(s) => self.tt.fields_of(s).get(i as usize).map(|f| f.ty),
            None => self.tt.get(t).and_then(|d| self.tt.parts_of(d).get(i as usize).copied()),
        };
        self.tt.vars.settle(ty.unwrap_or(ERR))
    }

    /// `x?`: what is not a value is returned.
    pub(super) fn attempt(&mut self, id: u32, n: Node) -> Val {
        let (from, at) = (self.c.ty(n.a), (n.start, n.end));
        let value = self.value(n.a);
        self.uses(value, at);
        let (back, on) = (self.label(), self.label());
        self.end([back, on]);
        self.place(back);
        let mut out = NO;
        if self.tt.kind(from) == Some(T::Result) && !self.dead {
            // The error is the last part of the result.
            let (error, ret) = (self.part_val(from, 1, value), self.ret);
            let t = self.part_type(from, 1);
            if n.b != NONE {
                // It becomes the error of the function first.
                let (d, scope) = (n.c, self.scope.len());
                if self.full { let to = self.held[d as usize]; self.hand_over(error, to, t, at); }
                if self.path_of[d as usize] != NONE { self.event(Event::Set(self.path_of[d as usize])) }
                if self.full { self.scope.push(d) }
                let made = self.value(n.b);
                if made != NO {
                    out = self.fresh(ret.1, NONE);
                    self.defines(out);
                    let (to, t) = (self.part_val(ret.1, 1, out), self.part_type(ret.1, 1));
                    self.relate(made, to, t, false, at);
                }
                self.scope.truncate(scope);
            } else if error != NO {
                out = self.fresh(ret.1, NONE);
                self.defines(out);
                let to = self.part_val(ret.1, 1, out);
                self.relate(error, to, t, false, at);
            }
        }
        self.leave(out, at);
        self.place(on);
        if !self.full || self.dead { return NO }
        let t = self.c.ty(id);
        let r = self.fresh(t, NONE);
        let value = self.part_val(from, 0, value);
        self.hand_over(value, r, t, at);
        r
    }

    // -------------------------------------------- Patterns

    /// The value that patterns are about. Nothing is read by this alone, but all that the
    /// variable has borrowed must still be there.
    fn subject(&mut self, id: u32, mut patterns: impl Iterator<Item = u32>) -> Spot {
        let ty = self.c.ty(id);
        let mut place = self.find(id, false);
        // What would last for ever does not if a pattern may change it.
        if place.root == NONE && self.full && !self.dead && let whole = whole_of(self.p, id) && self.lasts_anyway(whole, self.sure) && patterns.any(|p| self.changes(p)) { place.root = self.temporary() }
        // It must have got a value at some time.
        if self.c.decls.get(place.root as usize).is_some_and(|d| !d.init) { self.need(&place, self.span(id)) }
        self.touch(&place, self.span(id));
        Spot { behind: !self.full && self.tt.is_ref(ty) && !self.is_place(id), place: Place { ty, ..place } }
    }
    /// What `refs` references lead to.
    fn follow(&mut self, s: &Spot, refs: u32) -> Spot {
        let mut s = s.clone();
        for _ in 0..refs {
            if std::mem::replace(&mut s.behind, false) {
                s.place.shared |= self.tt.kind(s.place.ty) == Some(T::Ref);
                s.place.ty = self.behind_type(s.place.ty);
            } else { self.into_target(&mut s.place) }
        }
        s
    }
    fn inside(&mut self, s: &Spot, i: u32) -> Spot {
        let mut place = s.place.clone();
        if self.tt.kind(place.ty).is_some_and(|k| matches!(k, T::Array | T::Slice)) { self.into_list(&mut place, i) } else { self.into_part(&mut place, i) }
        Spot { place, behind: false }
    }
    /// Read what decides whether the pattern fits.
    fn test(&mut self, id: u32, s: &Spot) {
        if self.dead { return }
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => {}
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.test(sub, s) } }
            P::Value | P::Range => {
                let s = self.follow(s, refs);
                let number = p.kind == P::Value && { let t = self.c.ty(p.a); t < PRIMS && !is_float_ty(t) };
                self.read(&s, (p.start, p.end), if number { SWITCH } else { id })
            }
            P::Ref => { let s = self.follow(s, refs); self.test(p.a, &s) }
            P::Or => for i in 0..p.b { self.test(self.p.extra[(p.a + i) as usize], s) },
            P::Tuple | P::Variant | P::Struct => {
                let s = self.follow(s, refs);
                if p.kind != P::Tuple && p.c != NONE { self.read(&s, (p.start, p.end), NONE) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.test(q, &s) }
            }
            P::List => {
                let s = self.follow(s, refs);
                // How long it is.
                if self.tt.kind(s.place.ty) == Some(T::Slice) { self.read(&s, (p.start, p.end), NONE) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.test(q, &s) }
            }
        }
    }
    /// What the pattern tests is known from here on.
    fn keep_tests(&mut self, id: u32, s: &Spot) {
        self.noting = true;
        let dead = std::mem::replace(&mut self.dead, false);
        self.test(id, s);
        self.dead = dead;
        self.noting = false;
    }
    /// Collect every place a pattern inspects (and any reference prefixes along `DEREF` steps), deduplicated.
    fn collect_tested(&mut self, id: u32, s: &Spot, out: &mut Vec<Place>) {
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => {}
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.collect_tested(sub, s, out) } }
            P::Value | P::Range => { let s = self.follow(s, refs); self.push_guard_place(&s.place, out) }
            P::Ref => { let s = self.follow(s, refs); self.collect_tested(p.a, &s, out) }
            P::Or => for i in 0..p.b { self.collect_tested(self.p.extra[(p.a + i) as usize], s, out) },
            P::Tuple | P::Variant | P::Struct => {
                let s = self.follow(s, refs);
                if p.kind != P::Tuple && p.c != NONE { self.push_guard_place(&s.place, out) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.collect_tested(q, &s, out) }
            }
            P::List => {
                let s = self.follow(s, refs);
                if self.tt.kind(s.place.ty) == Some(T::Slice) { self.push_guard_place(&s.place, out) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.collect_tested(q, &s, out) }
            }
        }
    }
    fn push_guard_place(&self, p: &Place, out: &mut Vec<Place>) {
        if !out.iter().any(|e| e.root == p.root && e.steps == p.steps) { out.push(p.clone()) }
        if p.root == NONE || p.root as usize >= self.c.decls.len() || !p.steps.contains(&DEREF) { return }
        let (mut shared, mut t) = (false, self.tt.vars.settle(self.c.decls[p.root as usize].ty));
        for (k, &step) in p.steps.iter().enumerate() {
            if step == DEREF {
                let prefix = &p.steps[..k];
                if !out.iter().any(|e| e.root == p.root && e.steps == prefix) {
                    let mut q = Place::new(p.root, prefix.to_vec());
                    q.called = p.called.filter(|&c| c as usize <= k);
                    q.within = p.within.filter(|&(_, w)| w as usize <= k);
                    q.shared = shared;
                    out.push(q);
                }
                shared |= self.tt.kind(t) == Some(T::Ref);
                t = self.behind_type(t);
            } else {
                t = if step == INDEX { self.tt.get(t).map_or(ERR, |d| self.tt.vars.settle(d.elem)) } else { self.part_type(t, step) };
            }
        }
    }
    fn hold_guard_place(&mut self, p: &Place, at: (u32, u32)) {
        let mut places = vec![];
        self.push_guard_place(p, &mut places);
        // The binding borrows its place, but reference prefixes only need
        // protection against being replaced while the guard is running.
        for q in places {
            let kind = if q.steps.len() < p.steps.len() { Kind::Shallow } else { Kind::Shared };
            self.hold_one_guard_place(q, kind, at);
        }
    }
    /// Borrow `q` across a match guard. Temporaries and `&`-shared targets cannot be mutated directly,
    /// so keeping their non-outer regions live avoids creating redundant loans in large guarded matches (bx08).
    fn hold_one_guard_place(&mut self, q: Place, kind: Kind, at: (u32, u32)) {
        if q.root != NONE && (q.root as usize) < self.c.decls.len() && !q.shared {
            self.borrow(q, kind, at);
            return;
        }
        if !self.full {
            // In the quick walk, a reference inside a temporary (`match (&mut x,) { .. }`) must run full checks if mutated.
            if q.root != NONE && (q.root as usize) >= self.c.decls.len() && (q.exclusive || q.frozen) {
                self.clash = true;
            }
            return;
        }
        let via: Vec<u32> = q.via.iter().copied().filter(|&r| !self.l.is_outer(r)).collect();
        if !via.is_empty() {
            let v = self.pooled(&via);
            self.borrows.push(Borrow::value(v, ERR, at));
        }
        if q.val.n > 0 && self.regions_of(q.val).iter().any(|&r| !self.l.is_outer(r)) {
            self.borrows.push(Borrow::value(q.val, ERR, at));
        }
    }
    /// Can no value fit both, because they are different variants somewhere?
    fn apart(&self, a: u32, b: u32) -> bool {
        let [p, q] = [a, b].map(|i| self.p.pats[i as usize]);
        let inner = |p: Pat, id: u32| match p.kind { P::Bind => self.p.extra[p.a as usize + 3], P::Ref => p.a, _ => id };
        let (x, y) = (inner(p, a), inner(q, b));
        if x == NONE || y == NONE { return false }
        if (x, y) != (a, b) { return self.apart(x, y) }
        let all = |p: Pat, other: u32| (0..p.b).all(|i| self.apart(self.p.extra[(p.a + i) as usize], other));
        match (p.kind, q.kind) {
            (P::Or, _) => all(p, b),
            (_, P::Or) => all(q, a),
            (P::Variant | P::Struct, P::Variant | P::Struct) if p.c != q.c => true,
            (P::Variant | P::Struct, P::Variant | P::Struct) | (P::Tuple, P::Tuple) => {
                let [t, u] = [a, b].map(|i| { let mut t = self.tt.vars.settle(self.c.pats[i as usize].ty); while self.tt.is_ref(t) { t = self.behind_type(t) } t });
                let theirs = children(self.p, self.tt, &q, u);
                children(self.p, self.tt, &p, t).iter().any(|x| theirs.iter().any(|y| x.0 == y.0 && self.apart(x.1, y.1)))
            }
            _ => false,
        }
    }
    /// `what`: see `Flow::seen`.
    fn read(&mut self, s: &Spot, at: (u32, u32), what: u32) {
        let text = |i: u32| { let p = self.p.pats[i as usize]; self.p.raw(p.start, p.end) };
        let same = |k: u32| k == what || k < SWITCH && what < SWITCH && self.p.pats[k as usize].kind == self.p.pats[what as usize].kind && text(k) == text(what);
        if self.seen.iter().any(|(p, k)| p.root == s.place.root && p.steps == s.place.steps && same(*k)) { return }
        if self.noting { return self.seen.push((s.place.clone(), what)) }
        self.need(&s.place, at);
        self.access(Access::Read, &s.place, at);
        self.touch(&s.place, at);
    }

    /// Is there a `ref mut` in it?
    fn changes(&self, id: u32) -> bool {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => p.flags & (BY_REFERENCE | MUTABLE) == BY_REFERENCE | MUTABLE || { let sub = self.p.extra[p.a as usize + 3]; sub != NONE && self.changes(sub) },
            P::Ref => self.changes(p.a),
            P::Or | P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).any(|i| self.changes(self.p.extra[(p.a + first + i * step) as usize])),
            _ => false,
        }
    }
    /// Does it bind something by reference?
    fn lends(&self, id: u32) -> bool {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => p.flags & (BY_REFERENCE | IMPLICIT) != 0 || { let sub = self.p.extra[p.a as usize + 3]; sub != NONE && self.lends(sub) },
            P::Ref => self.lends(p.a),
            P::Or | P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).any(|i| self.lends(self.p.extra[(p.a + first + i * step) as usize])),
            _ => false,
        }
    }
    /// Does a pattern contain an or-pattern (`a | b`), so a guard on it may run more than once?
    fn has_or(&self, id: u32) -> bool {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Or => p.b > 1,
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; sub != NONE && self.has_or(sub) }
            P::Ref => self.has_or(p.a),
            P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).any(|i| self.has_or(self.p.extra[(p.a + first + i * step) as usize])),
            _ => false,
        }
    }
    /// The variables that a pattern binds.
    fn names(&self, id: u32, out: &mut Vec<u32>) {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => { out.push(p.b); let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.names(sub, out) } }
            P::Ref => self.names(p.a, out),
            P::Or | P::Struct | P::Tuple | P::Variant | P::List => for i in 0..p.b { self.names(self.p.extra[(p.a + first + i * step) as usize], out) },
            _ => {}
        }
    }
    /// Give the names in a pattern that fits their values. `look`: only for the condition of an
    /// arm, for which everything stays where it is.
    fn bind(&mut self, id: u32, s: &Spot, mut holds: For) {
        if self.dead { return }
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path | P::Value | P::Range => {}
            P::Ref => { let s = self.follow(s, refs); self.bind(p.a, &s, holds) }
            P::Or if { let mut names = vec![]; self.names(id, &mut names); !names.is_empty() } => {
                let join = self.label();
                let base = self.scope.len();
                let mut names = vec![];
                for i in 0..p.b {
                    let (this, other) = (self.label(), self.label());
                    self.end([this, if i + 1 < p.b { other } else { NONE }]);
                    self.place(this);
                    self.scope.truncate(base);
                    self.bind(self.p.extra[(p.a + i) as usize], s, holds.again());
                    if i == 0 { names = self.scope[base..].to_vec() }
                    self.jump(join);
                    self.place(other);
                }
                self.scope.truncate(base);
                self.scope.extend(names);
                self.place(join);
            }
            P::Or => {}
            P::Tuple | P::Variant | P::Struct | P::List => {
                let s = self.follow(s, refs);
                if self.full && matches!(holds, For::Arm) { self.said(says::PATTERN | id, s.place.ty, s.place.val, (p.start, p.end)); }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.bind(q, &s, holds.again()) }
            }
            P::Bind => {
                let sub = self.p.extra[p.a as usize + 3];
                // What is copied out of it comes before the whole is moved.
                if sub != NONE { self.bind(sub, s, holds.again()) }
                self.bind_name(&p, s, holds);
            }
        }
    }
    fn bind_name(&mut self, p: &Pat, s: &Spot, holds: For) {
        let (d, at) = (p.b, (p.start, p.end));
        let mut whole = s.clone();
        if s.place.steps.last().is_some_and(|i| i >> 28 == SPAN >> 28) {
            // Part of an array: its type is that of the name, or what that refers to.
            let t = self.tt.vars.settle(self.c.decls[d as usize].ty);
            whole.place.ty = if p.flags & (BY_REFERENCE | IMPLICIT) != 0 { self.behind_type(t) } else { t };
        }
        let s = &whole;
        let to = if self.full { self.held[d as usize] } else { NO };
        let look = matches!(holds, For::Guard(_));
        if p.flags & (BY_REFERENCE | IMPLICIT) != 0 {
            let change = !look && self.tt.kind(self.tt.vars.settle(self.c.decls[d as usize].ty)) == Some(T::RefMut);
            if let For::Next = holds { self.lend(&s.place, if change { Kind::Mut } else { Kind::Shared }, at, to); return }
            self.need(&s.place, at);
            if change { self.writable(&s.place, at) }
            self.access(if change { Access::Borrow } else { Access::Read }, &s.place, at);
            if to != NO { self.lend(&s.place, if change { Kind::Mut } else { Kind::Shared }, at, to); } else { self.clash = true }
        } else {
            if let For::Next = holds { return }
            let t = s.place.ty;
            let r = if look { self.copy(&s.place, t, at) } else { self.take_at(&s.place, t, at, false) };
            self.hand_over(r, to, t, at);
        }
        if let For::Guard(holds) = holds { holds.push((whole.place, at)) }
        let path = self.path_of[d as usize];
        if path != NONE { self.event(Event::Set(path)) }
        if self.full { self.scope.push(d) }
    }

    pub(super) fn match_expr(&mut self, id: u32, n: Node) -> Val {
        let t = self.c.ty(id);
        let value = self.fresh(t, NONE);
        let p = self.p;
        let s = self.subject(n.a, (0..n.c).map(|i| p.extra[(n.b + 3 * i) as usize]));
        let join = self.label();
        let mut tested = vec![];
        let guards = (0..n.c).any(|i| self.p.extra[(n.b + 3 * i + 1) as usize] != NONE);
        if guards {
            for i in 0..n.c { self.collect_tested(self.p.extra[(n.b + 3 * i) as usize], &s, &mut tested) }
        }
        // A guard that says no may lead to any of them.
        let arms: Vec<u32> = if guards { (0..n.c).map(|_| self.label()).collect() } else { vec![] };
        for i in 0..n.c {
            let [p, guard, body] = [0, 1, 2].map(|k| self.p.extra[(n.b + 3 * i + k) as usize]);
            let base = self.scope.len();
            self.test(p, &s);
            let (arm, next) = (if guards { arms[i as usize] } else { self.label() }, self.label());
            self.end([arm, next]);
            self.place(arm);
            let mut all = vec![];
            let mut more = vec![];
            if guard != NONE {
                let held = self.borrows.len();
                let at = self.span(guard);
                let repeat = if self.has_or(p) {
                    let l = self.label();
                    self.jump(l);
                    self.place(l);
                    l
                } else { NONE };
                // Nor may what the patterns look at be changed.
                for q in &tested { self.hold_one_guard_place(q.clone(), Kind::Shallow, at) }
                // Define guard loans at the join. A loan defined in just one
                // alternative but used on every path can otherwise remain live
                // through a sibling alternative into the next iteration (xl08).
                let mut holds = vec![];
                let mut names = vec![];
                self.names(p, &mut names);
                // The guard only looks at what they stand for: the arm makes them anew, and may borrow that in another way.
                let own: Vec<_> = if self.full { names.iter().map(|d| (*d, self.held[*d as usize])).collect() } else { vec![] };
                for &(d, v) in &own { self.held[d as usize] = self.regions_for(v.n as usize, d) }
                self.bind(p, &s, For::Guard(&mut holds));
                for (place, span) in holds { self.hold_guard_place(&place, span) }
                let outer = self.guarded.len();
                self.guarded.extend(names);
                let names = self.scope.len();
                let (yes, no) = (self.label(), self.label());
                self.condition(guard, yes, no);
                self.guarded.truncate(outer);
                for (d, v) in own { self.held[d as usize] = v }
                all = self.scope[base..].to_vec();
                more = self.scope.split_off(names);
                self.place(no);
                if self.full { self.bind(p, &s, For::Next) }
                self.use_from(held, at);
                if repeat != NONE {
                    let again = self.label();
                    self.end([again, next]);
                    self.place(again);
                    let saved = self.scope.split_off(base);
                    self.scope.extend_from_slice(&all);
                    self.unwind(base);
                    self.jump(repeat);
                    self.scope.extend(saved);
                } else if self.full && self.lends(p) {
                    // After a guard that says no, only the arms that the same value may fit look at it, and not at what
                    // is known. rustc lets all of them follow, whatever they fit. That matters for what is borrowed by then.
                    let saved = self.scope.split_off(base);
                    self.scope.extend_from_slice(&all);
                    self.unwind(base);
                    self.keep_tests(p, &s);
                    for k in i + 1..n.c {
                        let q = self.p.extra[(n.b + 3 * k) as usize];
                        if !self.apart(p, q) {
                            self.test(q, &s);
                            self.keep_tests(q, &s);
                        }
                        let other = self.label();
                        self.end([arms[k as usize], other]);
                        self.place(other);
                    }
                    self.seen.clear();
                    self.end([NONE; 2]);
                    self.scope.extend(saved);
                } else {
                    self.jump(next);
                }
                self.place(yes);
                self.use_from(held, at);
                self.borrows.truncate(held);
                self.unwind(base);
            }
            self.bind(p, &s, For::Arm);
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
        let s = self.subject(n.b, [n.a].into_iter());
        self.test(n.a, &s);
        let bind = self.label();
        self.end([bind, no]);
        self.place(bind);
        self.bind(n.a, &s, For::Arm);
        self.jump(yes);
    }

    /// `let p = x;`
    pub(super) fn unpack(&mut self, id: u32) {
        let n = self.node(id);
        let base = self.scope.len();
        let outer = std::mem::take(&mut self.lasting);
        let [p, ty] = [0, 1].map(|k| self.p.extra[(n.a + k) as usize]);
        let s = self.subject(n.b, [p].into_iter());
        if n.flags & HELD != 0 && s.place.root != NONE && let Some(i) = self.scope.iter().rposition(|r| *r == s.place.root) && i >= base {
            self.lasting.push(self.scope.remove(i));
        }
        if n.op == BIG_TY { self.typed(ty, s.place.ty, s.place.val, self.span(n.b)); }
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
        self.bind(p, &s, For::Arm);
        let names = self.scope.split_off(from);
        self.keep_lasting(base, outer);
        if n.flags & APART != 0 && let Some(i) = self.scope.iter().rposition(|r| *r == s.place.root) { self.scope.splice(i + 1..i + 1, names); } else { self.scope.extend(names) }
    }
}
