//! Values that own memory: freeing, moving away, copying and comparing them.
use super::*;

/// Something to be freed.
#[derive(Clone, Copy)]
pub(super) enum What {
    Value(Place, Tv),
    /// What a `for` has not yet taken out of a vector, of which address, capacity and
    /// length are in locals from the first on, and the next index in the second.
    Rest(u32, Local, Tv),
}
pub(super) struct Owned {
    what: What,
    /// Code that frees this and all before it on the way to a label, if there is some.
    exits: Vec<(Label, Label)>,
    /// The block in which it was moved away as a whole, or NONE.
    gone: u32,
    /// It lasts as long as the variable that is being declared.
    pub lasts: bool,
}

impl Lower<'_, '_> {
    // -------------------------------------------- Scopes

    /// Free the value at `p` when the current scope is left.
    pub(super) fn own(&mut self, p: Place, t: Tv) {
        if t >= STRUCT && self.tt.owns(&self.c.vars, t) { self.own_what(What::Value(p, t)) }
    }
    pub(super) fn own_what(&mut self, what: What) {
        debug_assert!(self.dead || !matches!(what, What::Value(Place::Val(..), _)), "this place is gone after the block");
        self.drops.push(Owned { what, exits: vec![], gone: NONE, lasts: false });
    }
    /// The value there now belongs to something else.
    pub(super) fn disown(&mut self, p: Place) {
        let Some(i) = self.drops.iter().rposition(|o| matches!(o.what, What::Value(q, _) if q == p)) else { return };
        self.drops.remove(i);
        for o in &mut self.drops[i..] { o.exits.clear() }
    }
    /// End a scope: free what was added since `drops` had this length.
    pub(super) fn unwind(&mut self, base: usize) {
        let mut kept = vec![];
        while self.drops.len() > base {
            let Some(o) = self.drops.pop() else { break };
            if o.lasts { kept.push(Owned { exits: vec![], ..o }); continue }
            if !self.dead && o.gone != self.blocks.len() as u32 { self.free(o.what) }
        }
        self.drops.extend(kept.into_iter().rev());
    }
    /// Go to `to`, freeing the same on the way.
    pub(super) fn leave(&mut self, base: usize, to: Label) {
        let next = self.way_out(base, to);
        self.jump(next);
    }
    /// Where to jump from here, now, to get to `to` in that way. All jumps there share that code.
    pub(super) fn way_out(&mut self, base: usize, to: Label) -> Label {
        if self.dead { return to }
        let known = |l: &Self, i: usize| l.drops[i].exits.iter().find(|e| e.0 == to).map(|e| e.1);
        let first = (base..self.drops.len()).rev().find(|&i| known(self, i).is_some());
        let mut next = first.and_then(|i| known(self, i)).unwrap_or(to);
        for i in first.map_or(base, |i| i + 1)..self.drops.len() {
            let label = self.label();
            // Something will jump to both, though that code comes later.
            self.expect(next);
            self.expect(label);
            self.drops[i].exits.push((to, label));
            self.later(label, Rest::Free(self.drops[i].what, next));
            next = label;
        }
        next
    }

    // -------------------------------------------- Freeing and moving

    pub(super) fn free(&mut self, what: What) {
        match what {
            What::Value(p, t) => self.drop_value(p, t),
            What::Rest(vec, next, elem) => {
                self.drop_elements(Place::Ptr(Local(vec), 0), Held::Local(next), Held::Local(Local(vec + 2)), elem);
                self.free_buffer(Place::Locals(vec));
            }
        }
    }
    /// Free what the value at `p`, which outlasts this block, owns.
    pub(super) fn drop_value(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if self.dead || !self.tt.owns(&self.c.vars, t) { return }
        match self.tt.get(t) {
            Some(d) if d.kind == Kind::Array => self.every(p, d, |l, p| l.drop_value(p, d.elem)),
            Some(d) if d.kind.is_compound() => self.drop_fields(p, t),
            Some(d) => {
                if !self.tt.owns(&self.c.vars, d.elem) { return self.free_buffer(p) }
                let (some, none) = (self.label(), self.label());
                self.if_owner(p, some, none);
                let v = self.view_at(p, t);
                let v = self.steady(v, CF);
                let len = self.held(v.len);
                self.drop_elements(v.at, Held::Num(0), len, d.elem);
                self.free_words(p);
                self.jump(none);
                self.place_label(none);
            }
            None if matches!(p, Place::Locals(_)) => self.drop_fields(p, t),
            None => {
                let Some(s) = self.tt.as_struct(t) else { return };
                let (callee, at) = (self.sigs.helper(s.sym, Helper::Drop), self.address(p));
                self.run(callee, vec![at], Ty::Unit);
            }
        }
    }
    pub(super) fn drop_fields(&mut self, p: Place, t: Tv) {
        self.for_ways(p, t, |l, ty| l.tt.owns(&l.c.vars, ty), |l, (first, count)| {
            for i in first..first + count {
                let (p, t) = l.field(p, t, i);
                l.drop_value(p, t);
            }
        });
    }
    /// Do something with the parts of a value, given by the first and how many there are. If
    /// it has variants, only with those with a part that is `wanted`, each in a block of its own.
    fn for_ways(&mut self, p: Place, t: Tv, wanted: impl Fn(&Self, Tv) -> bool, mut each: impl FnMut(&mut Self, (u32, u32))) {
        let shape = self.shape(t);
        if shape.tag == Ty::Unit {
            for &way in &shape.ways { each(self, way) }
            return;
        }
        let done = self.label();
        let mut cases = vec![];
        let mut ways = vec![];
        for (i, &(first, count)) in shape.ways.iter().enumerate() {
            let has = shape.parts[first as usize..][..count as usize].iter().any(|p| wanted(self, p.ty));
            let to = if has { let to = self.label(); ways.push((to, (first, count))); to } else { done };
            cases.push((i as i128, i as i128, to));
        }
        if ways.is_empty() { return }
        // One that has been moved away may have a number that none has.
        cases.push((shape.ways.len() as i128, i128::MAX, done));
        let tag = self.load(p, shape.tag);
        self.branch_on(tag, shape.tag, cases);
        for (label, way) in ways {
            self.place_label(label);
            each(self, way);
            self.jump(done);
        }
        self.place_label(done);
    }
    /// Make what is at `p` that variant, whose fields are written next. Only values with many
    /// scalars are always copied as a whole, so the others get those that it does not have too.
    pub(super) fn set_way(&mut self, p: Place, t: Tv, way: u32) {
        let shape = self.shape(t);
        let v = self.constant(shape.tag, way as u64);
        self.store(p, shape.tag, v);
        if matches!(p, Place::Locals(_) | Place::Zero) || !shape.varies() || shape.layout.scalars > BY_SCALARS { return }
        let mut own = vec![];
        let (first, count) = shape.ways[way as usize];
        for part in &shape.parts[first as usize..][..count as usize] { self.tt.scalars(&self.c.vars, part.ty, part.off, &mut own) }
        for (i, (ty, off)) in self.scalars(t).into_iter().enumerate().skip(1) {
            if own.iter().any(|o| o.1 == off) { continue }
            let zero = self.constant(ty, 0);
            self.store(Self::part(p, off, i as u32), ty, zero);
        }
    }
    /// Whether an `Option` is a `Some`, or a `Result` an `Err`.
    pub(super) fn second(&mut self, p: Place) -> Value {
        let (a, b) = (self.load(p, Ty::U8), self.constant(Ty::U8, 0));
        self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U8, a, b })
    }
    /// Go to `some` if the String or vector at `p` has memory. That block begins.
    fn if_owner(&mut self, p: Place, some: Label, none: Label) {
        let (a, b) = (self.word(p, 1), self.constant(Ty::Usize, 0));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a, b });
        self.end(Term::Branch { cond, then: some, els: none });
        self.place_label(some);
    }
    fn free_words(&mut self, p: Place) {
        let at = self.word(p, 0);
        self.emit(Inst::CallC { f: CFn::Free, args: vec![at] });
    }
    /// Free the memory of a String or vector whose elements are gone.
    pub(super) fn free_buffer(&mut self, p: Place) {
        let (some, none) = (self.label(), self.label());
        self.if_owner(p, some, none);
        self.free_words(p);
        self.jump(none);
        self.place_label(none);
    }
    /// Free what the elements from one index to before another own.
    pub(super) fn drop_elements(&mut self, at: Place, from: Held, to: Held, elem: Tv) {
        let elem = self.c.vars.settle(elem);
        if !self.tt.owns(&self.c.vars, elem) { return }
        let e = self.layout(elem);
        if self.is_plain_owner(elem) {
            let i = self.take(from);
            let (n, i2) = (self.take(to), i);
            let n = self.plain(BinOp::Sub, Ty::Usize, n, i2);
            let p = self.scaled(at, i, e);
            let p = self.address(p);
            self.run(f::free_all, vec![p, n], Ty::Unit);
            return;
        }
        self.each(from, to, |l, i| {
            let p = l.at_index(at, i, e);
            l.drop_value(p, elem);
        });
    }
    /// A String or a vector whose elements own nothing.
    fn is_plain_owner(&self, t: Tv) -> bool {
        self.tt.get(t).is_some_and(|d| matches!(d.kind, Kind::Vec | Kind::String) && !self.tt.owns(&self.c.vars, d.elem))
    }

    /// The value at `p` has been moved away. This does not end the block.
    pub(super) fn forget(&mut self, p: Place, t: Tv) {
        if self.dead || t < STRUCT || !self.tt.owns(&self.c.vars, t) { return }
        // The first field of a struct is at the same place as the struct.
        let (t, vars) = (self.c.vars.settle(t), &self.c.vars);
        for o in &mut self.drops {
            if matches!(o.what, What::Value(q, whole) if q == p && vars.settle(whole) == t) { o.gone = self.blocks.len() as u32 }
        }
        self.forget_parts(p, t);
    }
    fn forget_parts(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if !self.tt.owns(&self.c.vars, t) { return }
        if t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            if shape.tag != Ty::Unit {
                // Let it be a variant that owns nothing, or none at all.
                let free = |w: &(u32, u32)| !shape.parts[w.0 as usize..][..w.1 as usize].iter().any(|p| self.tt.owns(&self.c.vars, p.ty));
                let way = shape.ways.iter().position(free).unwrap_or(shape.ways.len());
                let v = self.constant(shape.tag, way as u64);
                return self.store(p, shape.tag, v);
            }
            for i in 0..shape.parts.len() as u32 {
                let (p, t) = self.field(p, t, i);
                self.forget_parts(p, t);
            }
            return;
        }
        let Some(d) = self.tt.get(t) else { return };
        if d.kind != Kind::Array {
            let zero = self.constant(Ty::Usize, 0);
            return self.set_word(p, 1, zero);
        }
        let e = self.layout(d.elem);
        if d.len <= SHORT || matches!(p, Place::Locals(_)) {
            for i in 0..d.len { self.forget_parts(Self::element(p, e, i), d.elem) }
            return;
        }
        let mut owners = vec![];
        self.owners(d.elem, 0, &mut owners);
        for off in owners {
            let args = vec![self.address(Self::part(p, off, 0)), self.constant(Ty::Usize, d.len), self.constant(Ty::Usize, e.size)];
            self.run(f::forget, args, Ty::Unit);
        }
    }
    /// Offsets of the Strings and vectors in a value, of all variants.
    fn owners(&self, t: Tv, off: u32, out: &mut Vec<u32>) {
        let t = self.c.vars.settle(t);
        if t >= STRUCT && t < DEF || self.tt.is_compound(t) {
            for f in &self.shape(t).parts { self.owners(f.ty, off + f.off, out) }
        } else if let Some(d) = self.tt.get(t) {
            match d.kind {
                Kind::Array => { let e = self.layout(d.elem); for i in 0..d.len { self.owners(d.elem, off + (i * e.size) as u32, out) } }
                Kind::Vec | Kind::String => out.push(off),
                _ => {}
            }
        }
    }
    /// The variable there has a value again.
    pub(super) fn alive(&mut self, p: Place) {
        for o in &mut self.drops { if matches!(o.what, What::Value(q, _) if q == p) { o.gone = NONE } }
    }

    // -------------------------------------------- Loops

    /// `body` for the index from `from` up to before `to`.
    pub(super) fn each(&mut self, from: Held, to: Held, body: impl FnOnce(&mut Self, Local)) {
        let i = self.new_local(Ty::Usize);
        let v = self.take(from);
        self.emit(Inst::Set(i, v));
        let (head, inner, exit) = (self.label(), self.label(), self.label());
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let (a, b) = (self.emit(Inst::Get(i)), self.take(to));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a, b });
        self.end(Term::Branch { cond, then: inner, els: exit });
        self.place_label(inner);
        body(self, i);
        self.step(i);
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
    }
    pub(super) fn step(&mut self, i: Local) {
        let (a, b) = (self.emit(Inst::Get(i)), self.constant(Ty::Usize, 1));
        let v = self.plain(BinOp::Add, Ty::Usize, a, b);
        self.emit(Inst::Set(i, v));
    }
    /// The element whose index is in a local, at a place that outlasts this block.
    pub(super) fn at_index(&mut self, base: Place, i: Local, e: Layout) -> Place {
        let i = self.emit(Inst::Get(i));
        let p = self.scaled(base, i, e);
        self.stable(p, CF)
    }
    /// `body` for every element of the array at `p`, which outlasts this block.
    fn every(&mut self, p: Place, d: Def, mut body: impl FnMut(&mut Self, Place)) {
        let e = self.layout(d.elem);
        if matches!(p, Place::Locals(_)) || d.len <= 4 {
            for i in 0..d.len { body(self, Self::element(p, e, i)) }
        } else {
            self.each(Held::Num(0), Held::Num(d.len), |l, i| { let p = l.at_index(p, i, e); body(l, p) });
        }
    }
    /// A length, for use while its view is steady.
    pub(super) fn held(&self, l: Length) -> Held {
        match l { Length::Known(n) => Held::Num(n), Length::Local(l) => Held::Local(l), Length::Val(v) => Held::Now(v) }
    }

    // -------------------------------------------- Copying

    /// Write a copy of the value at `from` to `to`, where nothing is. Both outlast
    /// this block.
    pub(super) fn clone_value(&mut self, from: Place, to: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if self.dead { return }
        if !self.tt.owns(&self.c.vars, t) { return self.copy(from, to, t) }
        match self.tt.get(t) {
            Some(d) if d.kind == Kind::Array => {
                let e = self.layout(d.elem);
                if matches!((from, to), (Place::Locals(_), _) | (_, Place::Locals(_))) || d.len <= 4 {
                    for i in 0..d.len { self.clone_value(Self::element(from, e, i), Self::element(to, e, i), d.elem) }
                } else {
                    self.each(Held::Num(0), Held::Num(d.len), |l, i| {
                        let (from, to) = (l.at_index(from, i, e), l.at_index(to, i, e));
                        l.clone_value(from, to, d.elem);
                    });
                }
            }
            Some(d) if d.kind.is_compound() => self.clone_fields(from, to, t),
            Some(d) => { let v = self.view_at(from, t); self.clone_list(v, to, d.elem) }
            None if matches!((from, to), (Place::Locals(_), _) | (_, Place::Locals(_))) => self.clone_fields(from, to, t),
            None => {
                let Some(s) = self.tt.as_struct(t) else { return };
                let callee = self.sigs.helper(s.sym, Helper::Clone);
                let args = vec![self.address(to), self.address(from)];
                self.run(callee, args, Ty::Unit);
            }
        }
    }
    pub(super) fn clone_fields(&mut self, from: Place, to: Place, t: Tv) {
        // The rest of an enum is copied as it is.
        let whole = self.shape(t).tag != Ty::Unit;
        if whole { self.copy(from, to, t) }
        self.for_ways(from, t, |l, ty| l.tt.owns(&l.c.vars, ty), |l, (first, count)| {
            for i in first..first + count {
                let ((from, f), (to, _)) = (l.field(from, t, i), l.field(to, t, i));
                if !whole || l.tt.owns(&l.c.vars, f) { l.clone_value(from, to, f) }
            }
        });
    }
    /// Make a vector or String at `to`, which outlasts this block, of copies of a list.
    pub(super) fn clone_list(&mut self, v: View, to: Place, elem: Tv) {
        let elem = self.c.vars.settle(elem);
        let e = self.layout(elem);
        let size = self.constant(Ty::Usize, e.size);
        if !self.tt.owns(&self.c.vars, elem) {
            let [at, n] = self.both(v);
            let new = self.run(f::copy_of, vec![at, n, size], Ty::Usize);
            return self.set_words(to, new, n, e);
        }
        if self.is_plain_owner(elem) {
            let [at, n] = self.both(v);
            let inner = self.tt.get(elem).map_or(0, |d| self.layout(d.elem).size);
            let inner = self.constant(Ty::Usize, inner);
            let new = self.run(f::copy_all, vec![at, n, inner], Ty::Usize);
            return self.set_words(to, new, n, e);
        }
        let v = self.steady(v, CF);
        let n = self.length(v.len);
        let new = self.run(f::reserve, vec![n, size], Ty::Usize);
        self.set_words(to, new, n, e);
        let new = Place::Ptr(self.new_local(Ty::Usize), 0);
        let at = self.word(to, 0);
        if let Place::Ptr(l, _) = new { self.emit(Inst::Set(l, at)); }
        self.each(Held::Num(0), self.held(v.len), |l, i| {
            let (from, to) = (l.at_index(v.at, i, e), l.at_index(new, i, e));
            l.clone_value(from, to, elem);
        });
    }
    /// The words of a vector with memory for as many elements as it has.
    pub(super) fn set_words(&mut self, to: Place, at: Value, len: Value, e: Layout) {
        self.set_word(to, 0, at);
        let cap = if e.size == 0 { self.constant(Ty::Usize, 0) } else { len };
        self.set_word(to, 1, cap);
        self.set_word(to, 2, len);
    }

    // -------------------------------------------- Comparing

    /// `==`, `<` and the like on anything but two scalars.
    pub(super) fn same(&mut self, n: Node) -> Value {
        let (s, t) = (self.ty(n.a), self.ty(n.b));
        let a = self.shown(n.a, self.flags(n.b));
        let b = self.shown(n.b, 0);
        self.same_values(n.op, a, s, b, t)
    }
    /// The same for operands that have been evaluated.
    pub(super) fn same_values(&mut self, op: u8, a: Shown, s: Tv, b: Shown, t: Tv) -> Value {
        // An array beside a vector or slice.
        let (a, b) = match (a, b) {
            (Shown::Place(p), Shown::List(_)) => (Shown::List(self.view_at(p, s)), b),
            (Shown::List(_), Shown::Place(p)) => (a, Shown::List(self.view_at(p, t))),
            both => both,
        };
        let v = match (a, b) {
            (Shown::List(a), Shown::List(b)) if self.is_text(s) => {
                if op < CMP + 2 {
                    let (a, b) = if self.is_literal(a) { (b, a) } else { (a, b) };
                    let v = self.matches(a, b, None);
                    return if op == CMP { v } else { self.emit(Inst::Not { ty: Ty::Bool, a: v }) };
                }
                let [p, n] = self.both(a);
                let [q, m] = self.both(b);
                let a = self.run(f::order_text, vec![p, n, q, m], Ty::I32);
                let b = self.constant(Ty::I32, 0);
                return self.emit(Inst::Cmp { op: CMPS[(op - CMP) as usize], ty: Ty::I32, a, b });
            }
            (Shown::List(a), Shown::List(b)) => {
                let elem = |l: &Self, t: Tv| l.tt.get(t).map_or(UNIT, |d| l.c.vars.settle(d.elem));
                let (s, t) = (elem(self, s), elem(self, t));
                self.joined(|l, no| l.compare_lists(a, s, b, t, no))
            }
            (Shown::Place(a), Shown::Place(b)) => self.equal(a, b, (s, t)),
            _ => NO_VALUE,
        };
        if op == CMP { v } else { self.emit(Inst::Not { ty: Ty::Bool, a: v }) }
    }
    /// Is `test` through without going to the label it is given?
    pub(super) fn joined(&mut self, test: impl FnOnce(&mut Self, Label)) -> Value {
        let result = self.new_local(Ty::Bool);
        let (no, join) = (self.label(), self.label());
        test(self, no);
        let v = self.constant(Ty::Bool, 1);
        self.emit(Inst::Set(result, v));
        self.jump(join);
        self.place_label(no);
        let v = self.constant(Ty::Bool, 0);
        self.emit(Inst::Set(result, v));
        self.jump(join);
        self.place_label(join);
        self.emit(Inst::Get(result))
    }
    fn is_flat(&self, t: Tv) -> bool { self.tt.is_flat(&self.c.vars, t) }
    /// Are two structs or arrays equal? This block ends if they are not small.
    fn equal(&mut self, a: Place, b: Place, (t, other): (Tv, Tv)) -> Value {
        let l = self.layout(t);
        if self.is_flat(t) {
            if l.scalars <= SHORT {
                let mut all = None;
                for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() {
                    let a = self.load(Self::part(a, off, i as u32), ty);
                    let b = self.load(Self::part(b, off, i as u32), ty);
                    let v = self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b });
                    all = Some(match all { Some(all) => self.plain(BinOp::And, Ty::Bool, all, v), None => v });
                }
                return all.unwrap_or_else(|| self.constant(Ty::Bool, 1));
            }
            if self.dense(t) == Some(l.size) {
                let size = self.constant(Ty::Usize, l.size);
                return self.same_bytes(a, b, size);
            }
        }
        let (a, b) = (self.stable(a, CF), self.stable(b, CF));
        self.joined(|l, no| l.compare(a, b, (t, other), no))
    }
    fn same_bytes(&mut self, a: Place, b: Place, size: Value) -> Value {
        let (a, b) = (self.address(a), self.address(b));
        let a = self.emit(Inst::CallC { f: CFn::Memcmp, args: vec![a, b, size] });
        let b = self.constant(Ty::I32, 0);
        self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::I32, a, b })
    }
    /// Go to `no` if a value is false, and otherwise on in a new block.
    pub(super) fn or_else(&mut self, cond: Value, no: Label) {
        let next = self.label();
        self.end(Term::Branch { cond, then: next, els: no });
        self.place_label(next);
    }
    /// Go to `no` if two values, at places that outlast this block, differ. Their types
    /// are the same but for the kinds of text and lists.
    pub(super) fn compare(&mut self, a: Place, b: Place, (s, t): (Tv, Tv), no: Label) {
        let (s, t) = (self.c.vars.settle(s), self.c.vars.settle(t));
        if s < PRIMS {
            let (x, y) = (self.load(a, machine(s)), self.load(b, machine(t)));
            if s == UNIT { return }
            let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: machine(s), a: x, b: y });
            return self.or_else(cond, no);
        }
        if self.is_text(s) {
            let (v, w) = (self.view_at(a, s), self.view_at(b, t));
            let cond = self.same_values(CMP, Shown::List(v), s, Shown::List(w), t);
            return self.or_else(cond, no);
        }
        if self.tt.is_ref(s) {
            let inner = |l: &Self, t: Tv| l.tt.get(t).map_or(UNIT, |d| l.c.vars.settle(d.elem));
            let (x, y) = (inner(self, s), inner(self, t));
            if self.is_wide(s) {
                let (v, w) = (self.words_at(a), self.words_at(b));
                let elems = (inner(self, x), inner(self, y));
                return self.compare_lists(v, elems.0, w, elems.1, no);
            }
            let (a, b) = (self.led(a, s), self.led(b, t));
            let (a, b) = (self.stable(a, CF), self.stable(b, CF));
            return self.compare(a, b, (x, y), no);
        }
        let l = self.layout(s);
        if self.is_flat(s) && s == t && (l.scalars <= SHORT || self.dense(s) == Some(l.size)) {
            let cond = self.equal(a, b, (s, t));
            return self.or_else(cond, no);
        }
        match (self.tt.get(s), self.tt.get(t)) {
            (Some(d), _) if d.kind.is_compound() => self.compare_fields(a, b, (s, t), no),
            (Some(d), Some(e)) => {
                let (v, w) = (self.view_at(a, s), self.view_at(b, t));
                self.compare_lists(v, self.c.vars.settle(d.elem), w, self.c.vars.settle(e.elem), no);
            }
            _ if matches!((a, b), (Place::Locals(_), _) | (_, Place::Locals(_))) || self.is_flat(s) => self.compare_fields(a, b, (s, t), no),
            _ => {
                let Some(s) = self.tt.as_struct(s) else { return };
                let callee = self.sigs.helper(s.sym, Helper::Eq);
                let args = vec![self.address(a), self.address(b)];
                let cond = self.run(callee, args, Ty::Bool);
                self.or_else(cond, no);
            }
        }
    }
    pub(super) fn compare_fields(&mut self, a: Place, b: Place, (s, t): (Tv, Tv), no: Label) {
        let tag = self.shape(s).tag;
        if tag != Ty::Unit {
            let (a, b) = (self.load(a, tag), self.load(b, tag));
            let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: tag, a, b });
            self.or_else(cond, no);
        }
        self.for_ways(a, s, |l, ty| l.layout(ty).scalars > 0, |l, (first, count)| {
            for i in first..first + count {
                let ((x, f), (y, g)) = (l.field(a, s, i), l.field(b, t, i));
                l.compare(x, y, (f, g), no);
            }
        });
    }
    /// Go to `no` if two lists with elements of these types differ.
    pub(super) fn compare_lists(&mut self, a: View, s: Tv, b: View, t: Tv, no: Label) {
        let (a, b) = (self.steady(a, CF), self.steady(b, CF));
        if !matches!((a.len, b.len), (Length::Known(n), Length::Known(m)) if n == m) {
            let (x, y) = (self.length(a.len), self.length(b.len));
            let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: x, b: y });
            self.or_else(cond, no);
        }
        self.compare_elements(a, s, b.at, t, no);
    }
    /// The same for as many elements as the first list has.
    pub(super) fn compare_elements(&mut self, a: View, s: Tv, b: Place, t: Tv, no: Label) {
        let (e, g) = (self.layout(s), self.layout(t));
        if self.is_flat(s) && self.dense(s) == Some(e.size) {
            let (n, size) = (self.length(a.len), self.constant(Ty::Usize, e.size));
            let size = if e.size == 1 { n } else { self.plain(BinOp::Mul, Ty::Usize, n, size) };
            let cond = self.same_bytes(a.at, b, size);
            return self.or_else(cond, no);
        }
        self.each(Held::Num(0), self.held(a.len), |l, i| {
            let (x, y) = (l.at_index(a.at, i, e), l.at_index(b, i, g));
            l.compare(x, y, (s, t), no);
        });
    }
    /// The size of all scalars together, if equal bytes mean equal values. It is
    /// less than the size of the whole when there is padding.
    fn dense(&self, t: Tv) -> Option<u64> {
        let t = self.c.vars.settle(t);
        if t >= STRUCT && t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            if shape.varies() { return None }
            return shape.parts.iter().map(|f| self.dense(f.ty)).sum::<Option<u64>>().map(|n| n + shape.tag.size() as u64);
        }
        if let Some(d) = self.tt.get(t) {
            return match d.kind { Kind::Array => Some(self.dense(d.elem)? * d.len), Kind::Fault => Some(1), _ => None };
        }
        (t != F64).then(|| machine(t).size() as u64)
    }
}
