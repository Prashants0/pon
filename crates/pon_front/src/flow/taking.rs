//! Values that patterns take apart, and those they are made of.
//!
//! As in rustc, the arms of a `match` are a chain: each can be reached from the one before,
//! whatever that one looks for (where that matters, `deciding` has the tests one by one). Looking for something reads only those parts that decide it,
//! and binding a name copies, moves or borrows the part it stands for.
use super::*;
use crate::check::children;
use crate::types::Kind as T;

/// A place that a pattern is about.
#[derive(Clone)]
pub(super) struct Spot {
    pub place: Place,
    /// The place is already what this reference leads to, as the quick walk has it.
    pub behind: bool,
}

type GuardPlaces = Vec<(Place, (u32, u32), bool)>;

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
        self.panics();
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
                    let (to, t) = if self.tt.kind(ret.1) == Some(T::Result) { (self.part_val(ret.1, 1, out), self.part_type(ret.1, 1)) } else { (out, ret.1) };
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
        if place.root == NONE && self.full && !self.dead && let whole = whole_of(self.p, id) && self.lasts_anyway(whole, self.sure) && patterns.any(|p| self.changes(p)) { place.root = self.temporary(ty) }
        // It must have got a value at some time.
        if self.c.decls.get(place.root as usize).is_some_and(|d| !d.init) { self.need(&place, self.span(id)) }
        self.touch(&place, self.span(id));
        Spot { behind: !self.full && self.tt.is_ref(ty) && !self.is_place(id), place: Place { ty, ..place } }
    }
    /// What `v[i]` leads to is what a call has lent, which goes on until every condition of the arms has been answered.
    fn lent_to_guards(&mut self, s: &mut Spot, change: bool, at: (u32, u32)) -> Val {
        if !self.full || self.dead { return NO }
        if s.place.root == NONE {
            let via: Vec<u32> = s.place.via.iter().copied().filter(|r| !self.l.is_outer(*r)).collect();
            return self.pooled(&via);
        }
        let Some(k) = s.place.called.map(|c| c as usize) else { return NO };
        let p = &s.place;
        let list = Place { steps: p.steps[..k].to_vec(), val: NO, whole: NO, called: None, within: p.within.filter(|w| w.1 as usize <= k), ..p.clone() };
        if change { self.writable(&list, at) }
        self.access(if change { Access::Borrow } else { Access::Read }, &list, at);
        let r = self.regions_for(1, NONE);
        self.lend(&list, if change { Kind::Mut } else { Kind::Shared }, at, r);
        let root = self.temporary(UNIT);
        let p = &mut s.place;
        let steps = [DEREF].into_iter().chain(p.steps.iter().copied().skip(k + 1)).collect();
        (p.root, p.steps, p.called, p.via) = (root, steps, None, self.l.pool[r.at as usize..][..1].to_vec());
        p.within = p.within.filter(|w| w.1 as usize > k).map(|w| (w.0, w.1 - k as u32));
        p.shared |= !change;
        p.exclusive |= change;
        r
    }
    /// What `refs` references lead to.
    pub(super) fn follow(&mut self, s: &Spot, refs: u32) -> Spot {
        let mut s = s.clone();
        for _ in 0..refs {
            if std::mem::replace(&mut s.behind, false) {
                s.place.shared |= self.tt.kind(s.place.ty) == Some(T::Ref);
                s.place.ty = self.behind_type(s.place.ty);
            } else { self.into_target(&mut s.place) }
        }
        s
    }
    pub(super) fn inside(&mut self, s: &Spot, i: u32) -> Spot {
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
                self.read(&s, (p.start, p.end));
                // Texts are compared by a call.
                if s.place.ty == STR || s.place.ty == REF_STR { self.panics() }
            }
            P::Ref => { let s = self.follow(s, refs); self.test(p.a, &s) }
            P::Or => for i in 0..p.b { self.test(self.p.extra[(p.a + i) as usize], s) },
            P::Tuple | P::Variant | P::Struct => {
                let s = self.follow(s, refs);
                if p.kind != P::Tuple && p.c != NONE { self.read(&s, (p.start, p.end)) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.test(q, &s) }
            }
            P::List => {
                let s = self.follow(s, refs);
                // How long it is.
                if self.tt.kind(s.place.ty) == Some(T::Slice) { self.read_length(&s, (p.start, p.end)) }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.test(q, &s) }
            }
        }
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
        if p.root == NONE || p.root as usize >= self.c.decls.len() || p.steps.is_empty() { return }
        let (mut shared, mut t) = (false, self.tt.vars.settle(self.c.decls[p.root as usize].ty));
        for (k, &step) in p.steps.iter().enumerate() {
            // What is in a `Box` is a field of it here.
            if step == DEREF || self.tt.boxed(t).is_some() {
                let prefix = &p.steps[..k];
                if !out.iter().any(|e| e.root == p.root && e.steps == prefix) {
                    let mut q = Place::new(p.root, prefix.to_vec());
                    q.called = p.called.filter(|&c| c as usize <= k);
                    q.within = p.within.filter(|&(_, w)| w as usize <= k);
                    q.shared = shared;
                    out.push(q);
                }
                shared |= self.tt.kind(t) == Some(T::Ref);
            }
            if step == DEREF { t = self.behind_type(t) } else {
                t = if step == INDEX { self.tt.get(t).map_or(ERR, |d| self.tt.vars.settle(d.elem)) } else { self.part_type(t, step) };
            }
        }
    }
    fn hold_guard_place(&mut self, p: &Place, at: (u32, u32), lent: bool) {
        let mut places = vec![];
        self.push_guard_place(p, &mut places);
        // A name for the value borrows its place, but reference prefixes only need
        // protection against being replaced while the guard is running.
        for q in places {
            if lent && q.steps.len() == p.steps.len() { continue }
            let kind = if q.steps.len() < p.steps.len() { Kind::Shallow } else { Kind::Shared };
            self.hold_one_guard_place(q, kind, at);
        }
    }
    /// Borrow `q` across a match guard. Temporaries and `&`-shared targets cannot be mutated directly, so for them it is
    /// enough that their lifetimes are in use (bx08).
    fn hold_one_guard_place(&mut self, q: Place, kind: Kind, at: (u32, u32)) {
        if q.root == NONE || self.full && q.shared { return }
        if (q.root as usize) >= self.c.decls.len() {
            // In the quick walk, a reference inside a temporary (`match (&mut x,) { .. }`) must run full checks if mutated.
            self.clash |= !self.full && (q.exclusive || q.frozen);
        } else if !self.full && q.exclusive {
            // It is lent to `match &mut x { .. }`, so nobody else may even look at it.
            let ty = q.ty;
            self.borrows.push(Borrow { place: q, kind: Kind::Mut, val: NO, ty, by: None, loan: NONE, at });
        } else if !q.shared { self.borrow(q, kind, at) }
    }
    pub(super) fn read_length(&mut self, s: &Spot, at: (u32, u32)) { self.look(s, How::Length, at) }
    pub(super) fn read(&mut self, s: &Spot, at: (u32, u32)) { self.look(s, How::Read, at) }
    fn look(&mut self, s: &Spot, how: How, at: (u32, u32)) {
        self.need(&s.place, at);
        if self.full { self.note(how, &s.place, at) } else { self.access(Access::Read, &s.place, at) }
        self.touch(&s.place, at);
    }

    /// Does it bind something by reference? `change`: by one that can change it.
    fn lends(&self, id: u32, change: bool) -> bool {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => p.flags & (BY_REFERENCE | IMPLICIT) != 0 && (!change || self.tt.kind(self.tt.vars.settle(self.c.decls[p.b as usize].ty)) == Some(T::RefMut))
                || { let sub = self.p.extra[p.a as usize + 3]; sub != NONE && self.lends(sub, change) },
            P::Ref => self.lends(p.a, change),
            P::Or | P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).any(|i| self.lends(self.p.extra[(p.a + first + i * step) as usize], change)),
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
    fn bind(&mut self, id: u32, s: &Spot, mut holds: Option<&mut GuardPlaces>) {
        if self.dead { return }
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path | P::Value | P::Range => {}
            P::Ref => { let s = self.follow(s, refs); self.bind(p.a, &s, holds) }
            P::Or if { let mut names = vec![]; self.names(id, &mut names); !names.is_empty() } => {
                if let Some(&(_, i)) = self.chosen.iter().find(|c| c.0 == id) { return self.bind(self.p.extra[(p.a + i) as usize], s, holds) }
                let join = self.label();
                let base = self.scope.len();
                let mut names = vec![];
                for i in 0..p.b {
                    let (this, other) = (self.label(), self.label());
                    self.end([this, if i + 1 < p.b { other } else { NONE }]);
                    self.place(this);
                    self.scope.truncate(base);
                    self.bind(self.p.extra[(p.a + i) as usize], s, holds.as_deref_mut());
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
                if self.full && holds.is_none() { self.said(says::PATTERN | id, s.place.ty, s.place.val, (p.start, p.end)); }
                for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(&s, i); self.bind(q, &s, holds.as_deref_mut()) }
            }
            P::Bind => {
                let sub = self.p.extra[p.a as usize + 3];
                // What is copied out of it comes before the whole is moved.
                if sub != NONE { self.bind(sub, s, holds.as_deref_mut()) }
                self.bind_name(&p, s, holds);
            }
        }
    }
    fn bind_name(&mut self, p: &Pat, s: &Spot, holds: Option<&mut GuardPlaces>) {
        let (d, at) = (p.b, (p.start, p.end));
        let mut whole = s.clone();
        if s.place.steps.last().is_some_and(|i| i >> 28 == SPAN >> 28) {
            // Part of an array: its type is that of the name, or what that refers to.
            let t = self.tt.vars.settle(self.c.decls[d as usize].ty);
            whole.place.ty = if p.flags & (BY_REFERENCE | IMPLICIT) != 0 { self.behind_type(t) } else { t };
        }
        let s = &whole;
        let to = if self.full { self.held[d as usize] } else { NO };
        let look = holds.is_some();
        // A reference is made once, before the condition of the arm, which only looks at it.
        let lent = p.flags & (BY_REFERENCE | IMPLICIT) != 0;
        let change = lent && self.tt.kind(self.tt.vars.settle(self.c.decls[d as usize].ty)) == Some(T::RefMut);
        if lent && !look && self.bound.contains(&d) {
        } else if lent {
            if look { self.bound.push(d) }
            self.need(&s.place, at);
            if change { self.writable(&s.place, at) }
            self.access(if change { Access::Borrow } else { Access::Read }, &s.place, at);
            if to != NO { self.lend(&s.place, if change { Kind::Mut } else { Kind::Shared }, at, to); } else { self.clash = true }
        } else {
            let t = s.place.ty;
            let r = if look { self.copy(&s.place, t, at) } else { self.take_at(&s.place, t, at, false) };
            self.hand_over(r, to, t, at);
        }
        if let Some(holds) = holds { holds.push((whole.place, at, lent)) }
        let path = self.path_of[d as usize];
        if path != NONE { self.event(Event::Set(path)) }
        if self.full { self.scope.push(d) }
    }

    /// Does it surely not move, change or lend as `&mut` anything? No if that takes more than `depth` steps to see.
    fn only_looks(&self, id: u32, depth: u32) -> bool {
        if depth == 0 { return false }
        let n = self.node(id);
        let looks = |id: u32| self.only_looks(id, depth - 1);
        // To use its value takes nothing away.
        let copied = |id: u32| {
            let (n, t) = (self.node(id), self.tt.vars.settle(self.c.ty(id)));
            t < PRIMS || t == REF_STR || self.tt.kind(t) == Some(T::Ref) || matches!(n.kind, K::Path) && n.op & (PASS_ON | PASS_MUT) == PASS_ON
        };
        match n.kind {
            K::Unit | K::Lit | K::Float | K::Bool | K::Char | K::Str | K::Const | K::Number => true,
            K::Path => n.op & PASS_MUT == 0,
            K::Field | K::Deref => looks(n.a),
            K::Not | K::Neg | K::Cast => copied(n.a) && looks(n.a),
            K::Ref => n.op & PASS_MUT == 0 && looks(n.a),
            K::Index | K::And | K::Or | K::Same => looks(n.a) && looks(n.b),
            K::Bin => copied(n.a) && copied(n.b) && looks(n.a) && looks(n.b),
            K::Call | K::Method => (0..n.c).all(|i| {
                let a = self.p.extra[(n.b + i) as usize];
                copied(a) && looks(a)
            }) && (n.kind == K::Call || looks(n.a) && match n.op {
                method::BY_REF => true,
                m if m < method::BY_VALUE => match METHODS[m as usize].takes { Takes::Look => true, Takes::Value => copied(n.a), _ => false },
                _ => false,
            }),
            _ => false,
        }
    }

    pub(super) fn match_expr(&mut self, id: u32, n: Node) -> Val {
        let t = self.c.ty(id);
        let value = self.fresh(t, NONE);
        let p = self.p;
        let mut s = self.subject(n.a, (0..n.c).map(|i| p.extra[(n.b + 3 * i) as usize]));
        let join = self.label();
        let part = |f: &Self, i: u32, k: u32| f.p.extra[(n.b + 3 * i + k) as usize];
        let patterns: Vec<u32> = (0..n.c).map(|i| part(self, i, 0)).collect();
        let mut tested = vec![];
        let mut decided = None;
        let (mut lent, mut still) = (NO, false);
        if (0..n.c).any(|i| part(self, i, 1) != NONE) {
            let change = s.place.called.is_some() && patterns.iter().any(|p| self.lends(*p, true));
            // Most conditions could not change it anyway.
            still = self.full && (0..n.c).all(|i| part(self, i, 1) == NONE || self.only_looks(part(self, i, 1), 8));
            if change || !still || s.place.root == NONE { lent = self.lent_to_guards(&mut s, change, self.span(n.a)) }
            let mut names = vec![];
            for &p in &patterns { self.collect_tested(p, &s, &mut tested); self.names(p, &mut names) }
            // Nothing looks at it.
            if tested.is_empty() && names.is_empty() { lent = NO }
            if self.full && !self.dead && (0..n.c).any(|i| part(self, i, 1) != NONE && self.lends(patterns[i as usize], false)) { decided = self.decide(&patterns, &s) }
        }
        for i in 0..n.c {
            let [p, guard, body] = [0, 1, 2].map(|k| part(self, i, k));
            let base = self.scope.len();
            let (arm, next) = (self.label(), self.label());
            let mut ways = vec![];
            if let Some(d) = &decided {
                ways = d.ways(i);
                // Where nothing is lent, or for very many, the condition is there once for all of them.
                if guard == NONE || ways.len() > 16 || !self.lends(p, false) {
                    let after = ways.iter().flat_map(|w| w.1.iter().copied()).collect();
                    for (w, _) in &ways { self.place(w.entry); self.jump(arm) }
                    ways = vec![(crate::flow::deciding::Leaf::at(arm), after)];
                }
            } else {
                self.test(p, &s);
                self.end([arm, next]);
            }
            let fits = if ways.is_empty() { arm } else { ways[0].0.entry };
            self.place(fits);
            let mut all = vec![];
            let mut more = vec![];
            let bound = self.bound.len();
            if guard != NONE {
                let body = self.label();
                let known = self.diags.len();
                for k in 0..ways.len().max(1) {
                    if k > 0 { self.place(ways[k].0.entry) }
                    let after = ways.get_mut(k).map(|w| (std::mem::take(&mut w.0.chosen), std::mem::take(&mut w.1)));
                    self.bound.truncate(bound);
                    let before = self.diags.len();
                    (all, more) = self.condition_of(p, guard, &s, (&tested, lent, still), next, after);
                    // The same condition again says the same.
                    if k > 0 { let new = self.diags.split_off(before); for d in new { if !self.diags[known..].iter().any(|o| o.code == d.code && (o.start, o.end) == (d.start, d.end)) { self.diags.push(d) } } }
                    self.jump(body);
                }
                self.place(body);
            }
            self.bind(p, &s, None);
            self.bound.truncate(bound);
            self.scope.append(&mut more);
            self.one_of(body, value, t);
            self.unwind(base);
            self.jump(join);
            if decided.is_some() { continue }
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
    /// The condition of an arm, after its pattern `p` has fitted. If it says no, the code goes on at `next`, or, with the choice in
    /// each `|`, at any of the places in `after`. Gives what is in scope there, and what the condition has bound for the arm.
    fn condition_of(&mut self, p: u32, guard: u32, s: &Spot, (tested, lent, still): (&[Place], Val, bool), next: u32, after: Option<(Vec<(u32, u32)>, Vec<u32>)>) -> (Vec<u32>, Vec<u32>) {
        let (base, held, bound) = (self.scope.len(), self.borrows.len(), self.bound.len());
        let at = self.span(guard);
        let (chosen, after) = after.map_or((vec![], None), |(c, a)| (c, Some(a)));
        let repeat = if after.is_none() && self.has_or(p) {
            let l = self.label();
            self.jump(l);
            self.place(l);
            l
        } else { NONE };
        if lent != NO { self.borrows.push(Borrow::value(lent, ERR, at)) }
        // Define guard loans at the join. A loan defined in just one
        // alternative but used on every path can otherwise remain live
        // through a sibling alternative into the next iteration (xl08).
        let mut holds = vec![];
        self.chosen = chosen;
        self.bind(p, s, Some(&mut holds));
        self.chosen.clear();
        // Nor may what the patterns look at be changed. That is said after the names have their references.
        if self.full {
            // What they are reached through, and what is in them, is still in use.
            let mut lives = vec![];
            for (q, lent) in tested.iter().map(|q| (q, false)).chain(holds.iter().map(|h| (&h.0, h.2))) {
                lives.extend_from_slice(&q.via);
                if !lent && q.val.n > 0 { lives.extend_from_slice(self.regions_of(q.val)) }
            }
            lives.sort_unstable();
            lives.dedup();
            lives.retain(|r| !self.l.is_outer(*r));
            if !lives.is_empty() { let v = self.pooled(&lives); self.borrows.push(Borrow::value(v, ERR, at)) }
        }
        if !still {
            for q in tested { self.hold_one_guard_place(q.clone(), Kind::Shallow, at) }
            for (place, span, lent) in holds { self.hold_guard_place(&place, span, lent) }
        }
        let mut names = vec![];
        self.names(p, &mut names);
        let outer = self.guarded.len();
        self.guarded.extend(names);
        let names = self.scope.len();
        let (yes, no) = (self.label(), self.label());
        self.condition(guard, yes, no);
        self.guarded.truncate(outer);
        let all = self.scope[base..].to_vec();
        let more = self.scope.split_off(names);
        self.place(no);
        self.use_from(held, at);
        if repeat != NONE || after.is_some() {
            if repeat != NONE {
                let again = self.label();
                self.end([again, next]);
                self.place(again);
            }
            let saved = self.scope.split_off(base);
            self.scope.extend_from_slice(&all);
            self.unwind(base);
            for to in after.unwrap_or_else(|| vec![repeat]) {
                let other = self.label();
                self.end([to, other]);
                self.place(other);
            }
            self.end([NONE; 2]);
            self.scope.extend(saved);
        } else {
            self.jump(next);
        }
        self.place(yes);
        self.use_from(held, at);
        self.let_go(held);
        let (names, bound) = (self.scope.split_off(base), &self.bound[bound..]);
        self.scope.extend(names.into_iter().filter(|d| !bound.contains(d)));
        self.unwind(base);
        (all, more)
    }

    /// `let p = x` as a condition.
    pub(super) fn fits(&mut self, n: Node, yes: u32, no: u32) {
        let s = self.subject(n.b, [n.a].into_iter());
        self.test(n.a, &s);
        let bind = self.label();
        self.end([bind, no]);
        self.place(bind);
        self.bind(n.a, &s, None);
        self.jump(yes);
    }

    /// `let p = x;`
    pub(super) fn unpack(&mut self, id: u32) {
        let n = self.node(id);
        let base = self.scope.len();
        self.lets.push((base, vec![]));
        let [p, ty] = [0, 1].map(|k| self.p.extra[(n.a + k) as usize]);
        let s = self.subject(n.b, [p].into_iter());
        if n.flags & HELD != 0 && s.place.root != NONE && let Some(i) = self.scope.iter().rposition(|r| *r == s.place.root) && i >= base {
            let temp = self.scope.remove(i);
            if let Some(l) = self.lets.last_mut() { l.1.push(temp) }
        }
        if n.op == BIG_TY { self.typed(ty, s.place.ty, s.place.val, self.span(n.b)); }
        self.test(p, &s);
        if n.c != NONE {
            let (fits, other) = (self.label(), self.label());
            self.end([fits, other]);
            self.place(other);
            // What the value needed is gone before the other branch.
            self.kill_early(base, self.lets.len() - 1);
            let lasting = self.lets.last_mut().map(|l| std::mem::take(&mut l.1));
            let inner = self.scope.len();
            self.value(n.c);
            self.unwind(inner);
            self.end([NONE; 2]);
            if let (Some(l), Some(all)) = (self.lets.last_mut(), lasting) { l.1 = all }
            self.place(fits);
        }
        let from = self.scope.len();
        self.bind(p, &s, None);
        let names = self.scope.split_off(from);
        self.keep_lasting(base);
        if n.flags & APART != 0 && let Some(i) = self.scope.iter().rposition(|r| *r == s.place.root) { self.scope.splice(i + 1..i + 1, names); } else { self.scope.extend(names) }
    }
}
