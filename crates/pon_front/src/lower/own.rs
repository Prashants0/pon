//! Values that own memory: freeing, moving away, copying and comparing them.
use super::*;

/// Something to be freed.
#[derive(Clone, Copy)]
pub(super) enum What {
    Value(Place, Tv),
    Fields(Place, Tv),
    Buffer(Place),
    CopyBack(Place, Place, Tv),
    Allocation(Local),
    Tail(Place, Local, Held, Tv),
    /// The elements at a place that are complete, of which a local has the number.
    Made(Place, Local, Tv),
    /// What a `for` has not yet taken out of a vector, of which address, capacity and
    /// length are in locals from the first on, and the next index in the second.
    Rest(u32, Local, Tv),
    /// A value at `Place` whose drop order was split by a pattern moving out of an array.
    Plan(Place, u32),
}
/// Custom drop order for a value containing a partially moved array.
#[derive(Clone)]
pub(super) enum Plan {
    Value(Place, Tv),
    /// Array pieces in drop order (reverse index order), each `(start, len, plan)`.
    Array(Vec<(u32, u32, Plan)>),
    /// Struct or tuple fields in drop order (forward field order), each `(field, plan)`.
    Fields(Vec<(u32, Plan)>),
    /// Enum `(place, type)` with custom plans for specific variants `(way, plan)`.
    Enum(Place, Tv, Vec<(u32, Plan)>),
}
pub(super) struct Owned {
    what: What,
    on_panic: bool,
    /// Code that frees this and all before it on the way to a label, if there is some.
    exits: Vec<(Label, Label)>,
    /// The block in which it was moved away as a whole, or NONE.
    gone: u32,
    /// It lasts as long as the variable that is being declared.
    pub lasts: bool,
    /// It is an argument or part of what is being put together, and goes with that.
    flight: bool,
    /// That is a whole expression with temporary values of its own, so they and its parts go away in turn.
    top: bool,
    /// The plan by which it goes away on a panic. As in rustc, that is still the one from before it got a new value.
    apart: Option<u32>,
}

impl Lower<'_, '_, '_> {
    // -------------------------------------------- Scopes

    /// Free the value at `p` when the current scope is left.
    pub(super) fn own(&mut self, p: Place, t: Tv) {
        if t >= STRUCT && self.tt.owns(&self.c.vars, t) { self.own_what(What::Value(p, t)) }
    }
    pub(super) fn own_what(&mut self, what: What) {
        debug_assert!(self.dead || !matches!(what, What::Value(Place::Val(..), _)), "this place is gone after the block");
        let on_panic = match pon_ir::Cleanup::current() {
            pon_ir::Cleanup::Off => false,
            pon_ir::Cleanup::All { .. } | pon_ir::Cleanup::Threads { .. } => true,
            pon_ir::Cleanup::Observable { .. } => match what {
                What::Allocation(_) | What::Buffer(_) => false,
                What::Plan(..) => true,
                What::CopyBack(..) => true, // A destructor can read the new vector header.
                What::Value(_, t) | What::Fields(_, t) | What::Tail(_, _, _, t) | What::Made(_, _, t) | What::Rest(_, _, t) =>
                    self.tt.observable_drop(&self.c.vars, t),
            },
        };
        self.drops.push(Owned { what, on_panic, exits: vec![], gone: NONE, lasts: false, flight: false, top: false, apart: None });
    }
    /// The same for a part of something that is not complete yet, until `disown`.
    pub(super) fn own_part(&mut self, p: Place, t: Tv) {
        let before = self.drops.len();
        self.own(p, t);
        if let Some(o) = self.drops.get_mut(before) { (o.flight, o.top) = (true, self.top) }
    }
    /// The same for a temporary value, which stays until the end of the statement, or with `lasts` as long as
    /// the variable. If that is left before, all that is not complete there goes away first.
    pub(super) fn own_temporary(&mut self, p: Place, t: Tv, lasts: bool) {
        let before = self.drops.len();
        self.own(p, t);
        if self.drops.len() == before { return }
        self.drops[before].lasts = lasts;
        let floor = self.floor.min(before);
        let at = floor + self.drops[floor..before].iter().rposition(|o| o.top || !o.flight && (o.lasts || !lasts)).map_or(0, |i| i + 1);
        if at == before { return }
        for o in &mut self.drops[at..] { o.exits.clear() }
        self.drops[at..].rotate_right(1);
    }
    /// Begin a scope of its own for temporary values. Gives where it begins in `drops`, and what to set `floor` to
    /// at its end.
    pub(super) fn scope(&mut self) -> (usize, usize) { let base = self.drops.len(); (base, std::mem::replace(&mut self.floor, base)) }
    /// What was added since `drops` had the length `from` goes away just before what is at `p`.
    pub(super) fn own_after(&mut self, p: Place, from: usize) {
        let Some(i) = self.drops[..from].iter().rposition(|o| matches!(o.what, What::Value(q, _) | What::Plan(q, _) if q == p)) else { return };
        for o in &mut self.drops[i + 1..] { o.exits.clear() }
        self.drops[i + 1..].rotate_left(from - i - 1);
    }
    /// The value there now belongs to something else.
    pub(super) fn disown(&mut self, p: Place) {
        let Some(i) = self.drops.iter().rposition(|o| matches!(o.what, What::Value(q, _) | What::Plan(q, _) if q == p)) else { return };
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
    /// End the statement that makes these variables: its temporary values, from `temps` on, go away, but for those
    /// that last. If one of them panics, the variables are there already.
    pub(super) fn declared(&mut self, temps: usize, mut names: Vec<Owned>) {
        let count = names.len();
        let early = self.cleanup && count > 0 && self.drops.len() > temps;
        if early {
            for o in &mut self.drops[temps..] { o.exits.clear() }
            self.drops.splice(temps..temps, names.drain(..));
        }
        self.unwind(temps + if early { count } else { 0 });
        for o in &mut self.drops[temps..] { o.lasts = false }
        if early && self.drops.len() > temps + count {
            for o in &mut self.drops[temps..] { o.exits.clear() }
            self.drops[temps..].rotate_left(count);
        }
        self.drops.append(&mut names);
    }
    /// Free the same, and give what that was, which other ways may still have to free.
    pub(super) fn free_from(&mut self, base: usize) -> Vec<Owned> {
        if self.cleanup {
            let leaving = self.drops.split_off(base);
            for o in &leaving { self.own_what(o.what) }
            for o in leaving.iter().rev() { self.drops.pop(); self.free(o.what) }
            return leaving;
        }
        for i in (base..self.drops.len()).rev() { self.free(self.drops[i].what) }
        self.drops.split_off(base)
    }
    pub(super) fn delay(&mut self, label: Label, rest: Rest, count: usize) {
        let live = if self.cleanup && !self.cleaning { self.drops[..count].iter().map(|o| o.what).collect() } else { vec![] };
        self.rest.push((label, self.depth, rest, live))
    }
    pub(super) fn pad(&mut self) -> Option<Label> {
        if !self.drops.iter().any(|o| o.on_panic) { return None }
        let resume = self.resume.unwrap_or_else(|| {
            let label = self.label();
            self.resume = Some(label);
            self.delay(label, Rest::Resume, 0);
            label
        });
        Some(self.way_out(0, resume))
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
            if Some(to) == self.resume && !self.drops[i].on_panic { continue }
            let label = self.label();
            // Something will jump to both, though that code comes later.
            self.expect(next);
            self.expect(label);
            self.drops[i].exits.push((to, label));
            let mut what = self.drops[i].what;
            if Some(to) == self.resume && let (What::Value(p, _), Some(plan)) = (what, self.drops[i].apart) { what = What::Plan(p, plan) }
            if Some(to) == self.resume { self.delay(label, Rest::Cleanup(what, next), 0) }
            else { self.delay(label, Rest::Free(what, next), i) }
            next = label;
        }
        next
    }

    // -------------------------------------------- Freeing and moving

    pub(super) fn free(&mut self, what: What) {
        match what {
            What::Value(p, t) => self.drop_value(p, t),
            What::Fields(p, t) => self.drop_fields(p, t),
            What::Buffer(p) => self.free_buffer(p),
            What::CopyBack(slot, home, t) => self.copy(slot, home, t),
            What::Allocation(l) => {
                let v = self.emit(Inst::Get(l));
                self.emit(Inst::CallC { f: CFn::Free, args: vec![v] });
            }
            What::Made(at, count, elem) => self.drop_elements(at, Held::Num(0), Held::Local(count), elem),
            What::Tail(at, next, end, elem) => self.drop_elements(at, Held::Local(next), end, elem),
            What::Rest(vec, next, elem) => {
                let base = self.drops.len();
                if self.cleanup && !self.cleaning { self.own_what(What::Buffer(Place::Locals(vec))) }
                self.drop_elements(Place::Ptr(Local(vec), 0), Held::Local(next), Held::Local(Local(vec + 2)), elem);
                self.drops.truncate(base);
                self.free_buffer(Place::Locals(vec));
            }
            What::Plan(_, idx) => {
                let plan = self.plans.as_ref().unwrap()[idx as usize].clone();
                self.free_plan(&plan);
            }
        }
    }
    /// Drop a place before overwriting it; if it had a split drop plan, follow it and reset to whole.
    #[inline]
    pub(super) fn drop_place(&mut self, p: Place, t: Tv) {
        if self.plans.is_some() && self.drop_planned(p, t) { return }
        self.drop_value(p, t);
    }
    #[cold]
    fn drop_planned(&mut self, p: Place, t: Tv) -> bool {
        let Some(i) = self.drops.iter().rposition(|o| matches!(o.what, What::Plan(q, _) if q == p)) else { return false };
        let What::Plan(_, idx) = self.drops[i].what else { return false };
        let plan = self.plans.as_ref().unwrap()[idx as usize].clone();
        // If that panics, the new value is there already.
        (self.drops[i].what, self.drops[i].apart) = (What::Value(p, t), Some(idx));
        for o in &mut self.drops[i..] { o.exits.clear() }
        self.free_plan(&plan);
        true
    }
    #[cold]
    #[inline(never)]
    fn free_plan(&mut self, plan: &Plan) {
        match plan {
            Plan::Value(p, t) => self.drop_value(*p, *t),
            Plan::Array(items) => self.free_plans(items.iter().map(|i| &i.2)),
            Plan::Fields(items) => self.free_plans(items.iter().map(|i| &i.1)),
            Plan::Enum(p, t, custom) => {
                let shape = self.shape(*t);
                if shape.tag == Ty::Unit {
                    if let Some((_, sub)) = custom.first() { self.free_plan(sub) } else { self.drop_fields(*p, *t) }
                    return;
                }
                let done = self.label();
                let mut cases = vec![];
                let mut ways = vec![];
                for (i, &(first, count)) in shape.ways.iter().enumerate() {
                    let has = shape.parts[first as usize..][..count as usize].iter().any(|part| self.tt.owns(&self.c.vars, part.ty));
                    let to = if has { let to = self.label(); ways.push((to, i as u32, (first, count))); to } else { done };
                    cases.push((i as i128, i as i128, to));
                }
                if ways.is_empty() { return }
                cases.push((shape.ways.len() as i128, i128::MAX, done));
                let tag = self.load(*p, shape.tag);
                self.branch_on(tag, shape.tag, cases);
                for (label, way, (first, count)) in ways {
                    self.place_label(label);
                    if let Some((_, sub)) = custom.iter().find(|(w, _)| *w == way) {
                        self.free_plan(sub);
                    } else {
                        let all: Vec<_> = (first..first + count).map(|i| { let (p, t) = self.field(*p, *t, i); Plan::Value(p, t) }).collect();
                        self.free_plans(all.iter());
                    }
                    self.jump(done);
                }
                self.place_label(done);
            }
        }
    }
    /// These go away in this order, also if one of them panics.
    fn free_plans<'p>(&mut self, all: impl DoubleEndedIterator<Item = &'p Plan>) {
        if !self.cleanup || self.cleaning { for p in all { self.free_plan(p) } return }
        let base = self.drops.len();
        for p in all.rev() {
            if let Plan::Value(p, t) = p { self.own(*p, *t); continue }
            let plans = self.plans.get_or_insert_default();
            plans.push(p.clone());
            let i = plans.len() as u32 - 1;
            self.own_what(What::Plan(Place::Zero, i));
        }
        self.unwind(base);
    }
    /// Find the drop entry for `p`, returning its index and current plan.
    pub(super) fn find_plan(&self, p: Place) -> Option<(usize, Plan)> {
        let i = self.drops.iter().rposition(|o| matches!(o.what, What::Value(q, _) | What::Plan(q, _) if q == p))?;
        let plan = match self.drops[i].what {
            What::Value(q, t) => Plan::Value(q, t),
            What::Plan(_, idx) => self.plans.as_ref()?[idx as usize].clone(),
            _ => return None,
        };
        Some((i, plan))
    }
    /// Replace the drop entry at `i` with a split drop plan.
    pub(super) fn set_plan(&mut self, i: usize, p: Place, plan: Plan) {
        let plans = self.plans.get_or_insert_with(|| Box::new(Vec::new()));
        let idx = match self.drops[i].what {
            What::Plan(_, idx) => { plans[idx as usize] = plan; idx }
            _ => { let idx = plans.len() as u32; plans.push(plan); idx }
        };
        self.drops[i].what = What::Plan(p, idx);
        for o in &mut self.drops[i..] { o.exits.clear() }
    }
    /// Free what the value at `p`, which outlasts this block, owns.
    pub(super) fn drop_value(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if self.dead || !self.tt.owns(&self.c.vars, t) { return }
        // If one part panics, the others go away before the program aborts. That takes a function.
        if self.cleaning && self.tt.as_struct(t).is_none() && self.tt.observable_drop(&self.c.vars, t) {
            let p = self.in_memory(p, t);
            let (callee, at) = (self.helper_of(t, Helper::Drop), self.address(p));
            self.run(callee, vec![at], Ty::Unit);
            return;
        }
        match self.tt.get(t) {
            Some(d) if d.kind == Kind::Array && self.cleanup && !self.cleaning => {
                if !matches!(p, Place::Locals(_)) { return self.drop_elements(p, Held::Num(0), Held::Num(d.len), d.elem) }
                let base = self.drops.len();
                let e = self.layout(d.elem);
                let elem = self.c.vars.settle(d.elem);
                for i in (0..d.len).rev() { self.own(Self::element(p, e, i), elem) }
                self.unwind(base);
            }
            Some(d) if d.kind == Kind::Array => self.every(p, d, |l, p| l.drop_value(p, d.elem)),
            Some(d) if d.kind.is_compound() => self.drop_fields(p, t),
            Some(d) => {
                if !self.tt.owns(&self.c.vars, d.elem) { return self.free_buffer(p) }
                let (some, none) = (self.label(), self.label());
                self.if_owner(p, some, none);
                let v = self.view_at(p, t);
                let v = self.steady(v, CF);
                let len = self.held(v.len);
                let base = self.drops.len();
                if self.cleanup && !self.cleaning { self.own_what(What::Buffer(p)) }
                self.drop_elements(v.at, Held::Num(0), len, d.elem);
                self.drops.truncate(base);
                self.free_words(p);
                self.jump(none);
                self.place_label(none);
            }
            None if self.has_own(t, Known::Drop) && self.shape(t).mark.is_none() => self.if_set(p, |l| { l.ask_trait(Known::Drop, "drop", t, &[p], None); }),
            None if matches!(p, Place::Locals(_)) && self.shape(t).mark.is_none() && !(self.cleaning && self.tt.observable_drop(&self.c.vars, t)) => self.drop_fields(p, t),
            None => {
                let p = self.in_memory(p, t);
                let (callee, at) = (self.helper_of(t, Helper::Drop), self.address(p));
                self.run(callee, vec![at], Ty::Unit);
            }
        }
    }
    /// Do something if the word at `p` is not 0.
    pub(super) fn if_set(&mut self, p: Place, then: impl FnOnce(&mut Self)) {
        let (some, none) = (self.label(), self.label());
        let (a, b) = (self.word(p, 0), self.constant(Ty::Usize, 0));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a, b });
        self.end(Term::Branch { cond, then: some, els: none });
        self.place_label(some);
        then(self);
        self.jump(none);
        self.place_label(none);
    }
    /// Say of a value with a mark whether it is there.
    pub(super) fn set_mark(&mut self, p: Place, shape: &Shape, there: u64) {
        let Some((off, scalar)) = shape.mark else { return };
        let v = self.constant(Ty::Usize, there);
        self.store(Self::part(p, off, scalar), Ty::Usize, v);
    }
    pub(super) fn drop_fields(&mut self, p: Place, t: Tv) {
        self.for_ways(p, t, |l, ty| l.tt.owns(&l.c.vars, ty), |l, (first, count)| {
            if l.cleanup && !l.cleaning {
                let base = l.drops.len();
                for i in (first..first + count).rev() {
                    let (p, t) = l.field(p, t, i);
                    l.own(p, t);
                }
                return l.unwind(base);
            }
            for i in first..first + count {
                let (p, t) = l.field(p, t, i);
                l.drop_value(p, t);
            }
        });
    }
    /// Do something with the parts of a value, given by the first and how many there are. If
    /// it has variants, only with those with a part that is `wanted`, each in a block of its own.
    pub(super) fn for_ways(&mut self, p: Place, t: Tv, wanted: impl Fn(&Self, Tv) -> bool, mut each: impl FnMut(&mut Self, (u32, u32))) {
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
        self.set_mark(p, &shape, 1);
        if matches!(p, Place::Locals(_) | Place::Zero) || !shape.varies() || shape.layout.scalars > BY_SCALARS { return }
        let mut own = vec![];
        let (first, count) = shape.ways[way as usize];
        for part in &shape.parts[first as usize..][..count as usize] { self.tt.scalars(&self.c.vars, part.ty, part.off, &mut own) }
        for (i, (ty, off)) in self.scalars(t).into_iter().enumerate().skip(1 + shape.mark.is_some() as usize) {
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
            let base = l.drops.len();
            if l.cleanup && !l.cleaning {
                let next = l.new_local(Ty::Usize);
                let v = l.emit(Inst::Get(i));
                l.emit(Inst::Set(next, v));
                l.step(next);
                l.own_what(What::Tail(at, next, to, elem));
            }
            l.drop_value(p, elem);
            l.drops.truncate(base);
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
    pub(super) fn forget_parts(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if !self.tt.owns(&self.c.vars, t) { return }
        if t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            if shape.mark.is_some() { return self.set_mark(p, &shape, 0) }
            if self.has_own(t, Known::Drop) {
                let zero = self.constant(Ty::Usize, 0);
                return self.set_word(p, 0, zero);
            }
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
    /// Offsets of what says whether the Strings, vectors and the like in a value own something, of all variants.
    fn owners(&self, t: Tv, off: u32, out: &mut Vec<u32>) {
        let t = self.c.vars.settle(t);
        if self.has_own(t, Known::Drop) { out.push(off + self.shape(t).mark.map_or(0, |m| m.0)) } else if t >= STRUCT && t < DEF || self.tt.is_compound(t) {
            for f in &self.shape(t).parts { self.owners(f.ty, off + f.off, out) }
        } else if let Some(d) = self.tt.get(t) {
            match d.kind {
                Kind::Array => { let e = self.layout(d.elem); for i in 0..d.len { self.owners(d.elem, off + (i * e.size) as u32, out) } }
                Kind::Vec | Kind::String => out.push(off + 8),
                _ => {}
            }
        }
    }
    /// The variable there has a value again.
    pub(super) fn alive(&mut self, p: Place) {
        for o in &mut self.drops { if matches!(o.what, What::Value(q, _) | What::Plan(q, _) if q == p) { o.gone = NONE } }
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
        if self.copies(t) { return self.copy(from, to, t) }
        if self.has_own(t, Known::Clone) { let (p, t) = self.ask_trait(Known::Clone, "clone", t, &[from], None); return self.copy(p, to, t) }
        match self.tt.get(t) {
            Some(d) if d.kind == Kind::Array => {
                let old = self.clone_pos.replace(Pos::LIBRARY);
                let (e, d) = (self.layout(d.elem), Def { elem: self.c.vars.settle(d.elem), ..d });
                if matches!((from, to), (Place::Locals(_), _) | (_, Place::Locals(_))) || d.len <= 4 {
                    let base = self.drops.len();
                    for i in 0..d.len {
                        self.clone_value(Self::element(from, e, i), Self::element(to, e, i), d.elem);
                        // If a later one panics, these go away from the first on.
                        if self.cleanup && i + 1 < d.len && !self.cleaning {
                            self.own_part(Self::element(to, e, i), d.elem);
                            for o in &mut self.drops[base..] { o.exits.clear() }
                            if self.drops.len() > base { self.drops[base..].rotate_right(1) }
                        }
                    }
                    self.drops.truncate(base);
                } else {
                    self.each(Held::Num(0), Held::Num(d.len), |l, i| {
                        let (source, copy) = (l.at_index(from, i, e), l.at_index(to, i, e));
                        l.making(What::Made(to, i, d.elem), |l| l.clone_value(source, copy, d.elem));
                    });
                }
                self.clone_pos = old;
            }
            Some(d) if d.kind.is_compound() => {
                let old = self.clone_pos.replace(Pos::LIBRARY);
                self.clone_fields(from, to, t);
                self.clone_pos = old;
            }
            Some(d) => {
                let old = self.clone_pos.replace(Pos::LIBRARY);
                let v = self.view_at(from, t);
                self.clone_list(v, to, d.elem);
                self.clone_pos = old;
            }
            None if matches!((from, to), (Place::Locals(_), _) | (_, Place::Locals(_)))
                && !self.derived_custom_clone(t) => self.clone_fields(from, to, t),
            None => {
                let from = self.in_memory(from, t);
                let out = if matches!(to, Place::Locals(_)) { self.new_slot(t) } else { to };
                let callee = self.helper_of(t, Helper::Clone);
                let args = vec![self.address(out), self.address(from)];
                self.run(callee, args, Ty::Unit);
                if out != to { self.copy(out, to, t) }
            }
        }
    }
    /// Does `t` derive `Clone` over a field with a custom `Clone` impl (such as `RefCell`)?
    fn derived_custom_clone(&self, t: Tv) -> bool {
        !self.sigs.check_only
            && self.tt.custom(&self.c.vars, t, Known::Clone)
            && self.tt.as_struct(t).is_some_and(|s| !is_std(s.sym)
                && matches!(self.sigs.signature(s.sym), Some(Sig::Struct(d)) if d.clone_at.1 > 0))
    }
    /// Is `clone` of it nothing but a copy?
    pub(super) fn copies(&self, t: Tv) -> bool { !self.tt.owns(&self.c.vars, t) && !self.tt.custom(&self.c.vars, t, Known::Clone) }
    pub(super) fn clone_fields(&mut self, from: Place, to: Place, t: Tv) {
        // The rest of an enum is copied as it is.
        let whole = self.shape(t).tag != Ty::Unit;
        if whole { self.copy(from, to, t) } else { let shape = self.shape(t); self.set_mark(to, &shape, 1) }
        self.for_ways(from, t, |l, ty| !l.copies(ty), |l, (first, count)| {
            let base = l.drops.len();
            for i in first..first + count {
                let ((from, f), (to, _)) = (l.field(from, t, i), l.field(to, t, i));
                if !whole || !l.copies(f) { l.clone_value(from, to, f) }
                if l.cleanup && !l.cleaning && i + 1 < first + count { let f = l.c.vars.settle(f); l.own_part(to, f) }
            }
            l.drops.truncate(base);
        });
    }
    /// Make a vector or String at `to`, which outlasts this block, of copies of a list.
    pub(super) fn clone_list(&mut self, v: View, to: Place, elem: Tv) {
        let elem = self.c.vars.settle(elem);
        let e = self.layout(elem);
        let size = self.constant(Ty::Usize, e.size);
        if self.copies(elem) {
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
        let base = self.drops.len();
        if self.cleanup && !self.cleaning { self.own_what(What::Buffer(to)) }
        let prev_clone = self.clone_pos.take();
        self.each(Held::Num(0), self.held(v.len), |l, i| {
            let (from, to) = (l.at_index(v.at, i, e), l.at_index(new, i, e));
            l.making(What::Made(new, i, elem), |l| l.clone_value(from, to, elem));
        });
        self.drops.truncate(base);
        self.clone_pos = prev_clone;
    }
    /// Do something, and if it panics, free this.
    pub(super) fn making(&mut self, what: What, make: impl FnOnce(&mut Self)) {
        let base = self.drops.len();
        if self.cleanup && !self.cleaning { self.own_what(what) }
        make(self);
        self.drops.truncate(base);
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
        self.same_values(n.op, a, s, b, t, n.op == CMP + 1)
    }
    /// The same for operands that have been evaluated.
    pub(super) fn same_values(&mut self, op: u8, a: Shown, s: Tv, b: Shown, t: Tv, ne: bool) -> Value {
        // Any two `()` are equal.
        if s == UNIT { return self.constant(Ty::Bool, matches!(op - CMP, 0 | 3 | 5) as u64) }
        // An array beside a vector or slice.
        let (a, b) = match (a, b) {
            (Shown::Place(p), Shown::List(_)) => (Shown::List(self.view_at(p, s)), b),
            (Shown::List(_), Shown::Place(p)) => (a, Shown::List(self.view_at(p, t))),
            both => both,
        };
        if op >= CMP + 2 && !self.is_text(s) {
            let v = match (a, b) {
                (Shown::List(a), Shown::List(b)) => { let elem = self.tt.get(s).map_or(UNIT, |d| self.c.vars.settle(d.elem)); self.order_lists(a, b, elem, false) }
                (Shown::Place(a), Shown::Place(b)) => return self.order_test(a, b, s, op),
                _ => NO_VALUE,
            };
            return self.is_ordered(op, v);
        }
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
            (Shown::Place(a), Shown::Place(b)) => self.equal(a, b, (s, t), ne),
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
    fn is_flat(&self, t: Tv) -> bool { self.tt.is_flat(&self.c.vars, t) && !self.tt.custom(&self.c.vars, t, Known::PartialEq) }
    /// Are two structs or arrays equal? This block ends if they are not small.
    fn equal(&mut self, a: Place, b: Place, (t, other): (Tv, Tv), ne: bool) -> Value {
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
        self.joined(|l, no| l.compare(a, b, (t, other), no, ne))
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
    pub(super) fn compare(&mut self, a: Place, b: Place, (s, t): (Tv, Tv), no: Label, ne: bool) {
        let (s, t) = (self.c.vars.settle(s), self.c.vars.settle(t));
        if is_single(s) {
            let (x, y) = (self.load(a, machine(s)), self.load(b, machine(t)));
            if s == UNIT { return }
            let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: machine(s), a: x, b: y });
            return self.or_else(cond, no);
        }
        if self.is_text(s) {
            let (v, w) = (self.view_at(a, s), self.view_at(b, t));
            let cond = self.same_values(CMP, Shown::List(v), s, Shown::List(w), t, false);
            return self.or_else(cond, no);
        }
        if self.tt.is_ref(s) || self.tt.is_ref(t) {
            let inner = |l: &Self, t: Tv| l.tt.get(t).map_or(UNIT, |d| l.c.vars.settle(d.elem));
            let (x, y) = (inner(self, s), inner(self, t));
            if self.behind_words(s) != s { return self.ask_equal(a, b, x, no, ne) }
            if self.is_wide(s) || self.is_wide(t) || self.tt.is_ref(s) != self.tt.is_ref(t) {
                // The other can lead to a `Vec` or an array.
                let view = |l: &mut Self, at: Place, t: Tv, to: Tv| {
                    if l.is_wide(t) { return (l.words_at(at), inner(l, to)) }
                    if !l.tt.is_ref(t) { return (l.view_at(at, t), to) }
                    let p = l.led(at, t);
                    (l.view_at(p, to), inner(l, to))
                };
                let ((v, s), (w, t)) = (view(self, a, s, x), view(self, b, t, y));
                return self.compare_lists(v, s, w, t, no);
            }
            let (a, b) = (self.led(a, s), self.led(b, t));
            let (a, b) = (self.stable(a, CF), self.stable(b, CF));
            return self.compare(a, b, (x, y), no, ne);
        }
        let l = self.layout(s);
        if self.is_flat(s) && s == t && (l.scalars <= SHORT || self.dense(s) == Some(l.size)) {
            let cond = self.equal(a, b, (s, t), false);
            return self.or_else(cond, no);
        }
        match (self.tt.get(s), self.tt.get(t)) {
            (Some(d), _) if d.kind.is_compound() => self.compare_fields(a, b, (s, t), no, ne && d.kind == Kind::Tuple),
            (Some(d), Some(e)) => {
                let (v, w) = (self.view_at(a, s), self.view_at(b, t));
                self.compare_lists(v, self.c.vars.settle(d.elem), w, self.c.vars.settle(e.elem), no);
            }
            _ if self.has_own(s, Known::PartialEq) => self.ask_equal(a, b, s, no, ne),
            _ if matches!((a, b), (Place::Locals(_), _) | (_, Place::Locals(_))) || self.is_flat(s) => self.compare_fields(a, b, (s, t), no, false),
            _ => {
                let callee = self.helper_of(s, Helper::Eq);
                let args = vec![self.address(a), self.address(b)];
                let cond = self.run(callee, args, Ty::Bool);
                self.or_else(cond, no);
            }
        }
    }
    /// The same for a type with an `eq` of its own. That of a `dyn` is at the two words that lead to it.
    fn ask_equal(&mut self, a: Place, b: Place, t: Tv, no: Label, ne: bool) {
        // A tuple forwards != to its fields. Derived types and assert_ne! negate eq.
        let ne = ne && self.forwards_operator(t, Known::PartialEq);
        let (p, _) = self.ask_trait(Known::PartialEq, if ne { "ne" } else { "eq" }, t, &[a, b], None);
        let cond = self.load(p, Ty::Bool);
        let cond = if ne { self.emit(Inst::Not { ty: Ty::Bool, a: cond }) } else { cond };
        self.or_else(cond, no);
    }
    pub(super) fn compare_fields(&mut self, a: Place, b: Place, (s, t): (Tv, Tv), no: Label, ne: bool) {
        let tag = self.shape(s).tag;
        if tag != Ty::Unit {
            let (a, b) = (self.load(a, tag), self.load(b, tag));
            let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: tag, a, b });
            self.or_else(cond, no);
        }
        self.for_ways(a, s, |l, ty| l.layout(ty).scalars > 0 || l.tt.custom(&l.c.vars, ty, Known::PartialEq), |l, (first, count)| {
            for i in first..first + count {
                let ((x, f), (y, g)) = (l.field(a, s, i), l.field(b, t, i));
                l.compare(x, y, (f, g), no, ne);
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
            // Slice equality stops at the first pair for which ne returns true.
            l.compare(x, y, (s, t), no, true);
        });
    }
    /// The size of all scalars together, if equal bytes mean equal values. It is
    /// less than the size of the whole when there is padding.
    fn dense(&self, t: Tv) -> Option<u64> {
        let t = self.c.vars.settle(t);
        if t >= STRUCT && t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            if shape.varies() || shape.mark.is_some() { return None }
            return shape.parts.iter().map(|f| self.dense(f.ty)).sum::<Option<u64>>().map(|n| n + shape.tag.size() as u64);
        }
        if let Some(d) = self.tt.get(t) {
            return match d.kind { Kind::Array => Some(self.dense(d.elem)? * d.len), Kind::Fault => Some(1), _ => None };
        }
        (!is_float_ty(t)).then(|| self.layout(t).size)
    }
}
