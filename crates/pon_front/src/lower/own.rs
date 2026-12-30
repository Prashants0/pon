//! Values that own memory: freeing, moving away, copying and comparing them.
use super::*;
use super::choose::{Cut, Up, merge_cut, merge_cut_into};
use std::collections::HashMap;

/// Something to be freed.
#[derive(Clone, Copy)]
pub(super) enum What {
    Value(Place, Tv),
    Fields(Place, Tv),
    Buffer(Place),
    CopyBack(Place, Place, Tv),
    Allocation(Local),
    /// What the library mends if there is a panic, see `special::ON_PANIC`.
    Mend([Local; 4], u32),
    PutBack(Place, Tv, Local),
    /// The stream that the statement writes to, for programs with threads.
    Stream(Local),
    Tail(Place, Local, Held, Tv),
    /// The elements at a place that are complete, of which a local has the number.
    Made(Place, Local, Tv),
    /// What goes away in pieces, by its number in `plans`.
    Plan(u32),
    /// What a `for` has not yet taken out of a vector, of which address, capacity and
    /// length are in locals from the first on, and the next index in the second.
    Rest(u32, Local, Tv),
}
/// Which values patterns may have moved something out of, that is or was part of an array. This belongs
/// to a point of the program: where ways meet, it is what any of them brings.
/// Key for O(1) lookup of a place in `Cuts::by_place` (type compared structurally via `Types::same`).
type PlaceKey = (u8, u32, u32);
fn place_key(p: Place) -> PlaceKey {
    match p {
        Place::Zero => (0, 0, 0),
        Place::Locals(l) => (1, l, 0),
        Place::Slot(s, off) => (2, s.0, off),
        Place::Ptr(l, off) => (3, l.0, off),
        Place::Val(v, off) => (4, v.0, off),
    }
}
#[derive(Default)]
pub(super) struct Cuts {
    pub(super) now: Split,
    /// The same at labels that something jumps to, by their numbers. With `true`, the code there frees one
    /// value on the way out, and only that matters.
    at: Vec<Option<(bool, Split)>>,
    /// Function-wide cuts per declaration, collected before lowering.
    pub(super) whole: Vec<Option<Rc<Cut>>>,
    /// Arm roots and binding patterns absent from all reachable decision rows.
    pub(super) unreachable: std::collections::HashSet<u32>,
    /// Active owned variables (and their cuttable fields) that have a function-wide cut, for O(1) lookup on whole-move.
    by_place: HashMap<PlaceKey, Vec<(Tv, Place, Tv, Cut, Rc<Cut>)>>,
}
/// Values that go away in pieces. Most of them are the same in many places.
type Split = Rc<Vec<Rc<Piece>>>;
/// One of them, by place and type: the first field of a struct is where the struct is.
pub(super) struct Piece {
    pub(super) at: Place,
    pub(super) ty: Tv,
    pub(super) cut: Cut,
    /// Function-wide cut for this value, shared across all points.
    all: Rc<Cut>,
    /// Where it was in `drops` when it was last looked for.
    seen: Cell<u32>,
}
/// The order in which such a value goes away.
#[derive(Clone)]
pub(super) enum Plan {
    Value(Place, Tv),
    /// The pieces of an array, the last first.
    Array(Vec<Plan>),
    /// The fields of a struct or tuple, in their order.
    Fields(Vec<Plan>),
    /// Enum `(place, type)` with custom plans for specific variants `(way, plan)`.
    Enum(Place, Tv, Vec<(u32, Plan)>),
    /// `Box` `(place, box_type, dyn_sub_cut, all_sub_cut)` whose inner value drops in pieces before freeing.
    Box(Place, Tv, Cut, Cut),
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
}

impl Owned {
    /// Is it a value for which `f` holds?
    pub(super) fn has_part(&self, f: impl Fn(Place, Tv) -> bool) -> bool { matches!(self.what, What::Value(p, t) | What::Fields(p, t) if f(p, t)) }
}
impl Lower<'_, '_, '_> {
    // -------------------------------------------- Scopes

    /// Free the value at `p` when the current scope is left.
    pub(super) fn own(&mut self, p: Place, t: Tv) {
        if t >= STRUCT && self.tt.owns(&self.c.vars, t) { self.begins(p, t); self.own_what(What::Value(p, t)) }
    }
    /// The same for a part of a value, some of which may be gone.
    pub(super) fn own_still(&mut self, p: Place, t: Tv) {
        if t >= STRUCT && self.tt.owns(&self.c.vars, t) { self.own_what(What::Value(p, t)) }
    }
    /// The same for a named variable `d`, registering its function-wide cut if it has one.
    pub(super) fn own_decl(&mut self, d: u32, p: Place, t: Tv) {
        self.own(p, t);
        if self.cuts.is_some() { self.register_whole(d, p, t) }
    }
    #[cold]
    #[inline(never)]
    fn register_whole(&mut self, d: u32, p: Place, t: Tv) {
        let Some(all) = self.whole_cut(d) else { return };
        let t = self.c.vars.settle(t);
        let p = self.own_place(p, t);
        let mut entries = vec![(place_key(p), (t, p, t, (*all).clone(), Rc::clone(&all)))];
        self.register_fields(p, t, &all, p, t, &all, &mut vec![], &mut entries);
        if let Some(cuts) = &mut self.cuts {
            for (k, v) in entries {
                let bucket = cuts.by_place.entry(k).or_default();
                if let Some(slot) = bucket.iter_mut().find(|e| e.0 == v.0) { *slot = v } else { bucket.push(v) }
            }
        }
    }
    fn register_fields(&mut self, cur_p: Place, cur_t: Tv, cur_cut: &Cut, root_p: Place, root_t: Tv, all: &Rc<Cut>, path: &mut Vec<u32>, out: &mut Vec<(PlaceKey, (Tv, Place, Tv, Cut, Rc<Cut>))>) {
        let Cut::Fields(list) = cur_cut else { return };
        for (f, sub) in list {
            let (fp, ft) = self.field(cur_p, cur_t, *f);
            let ft = self.c.vars.settle(ft);
            path.push(*f);
            let mut wrapped = sub.clone();
            for &pf in path.iter().rev() { wrapped = Cut::Fields(vec![(pf, wrapped)]) }
            out.push((place_key(fp), (ft, root_p, root_t, wrapped, Rc::clone(all))));
            self.register_fields(fp, ft, sub, root_p, root_t, all, path, out);
            path.pop();
        }
    }
    /// A whole variable or field with a function-wide array cut was moved: in rustc's `MaybeUninitialized`
    /// dataflow this marks its sub-paths uninitialized, so joining with a live path drops it in pieces.
    #[cold]
    #[inline(never)]
    fn cut_forgotten(&mut self, p: Place, t: Tv) {
        let found = self.cuts.as_ref()
            .and_then(|c| c.by_place.get(&place_key(p)))
            .and_then(|bucket| bucket.iter().find(|e| e.0 == t || self.tt.same(e.0, t)))
            .map(|e| (e.1, e.2, e.3.clone(), Rc::clone(&e.4)));
        let Some((root_p, root_t, cut, all)) = found else { return };
        self.set_cut(root_p, root_t, cut, all);
    }
    pub(super) fn own_what(&mut self, what: What) {
        debug_assert!(self.dead || !matches!(what, What::Value(Place::Val(..), _)), "this place is gone after the block");
        if self.cuts.is_some() { self.whole_again(what) }
        let on_panic = self.cleanup && match pon_ir::Cleanup::current() {
            pon_ir::Cleanup::Off => false,
            pon_ir::Cleanup::All { .. } | pon_ir::Cleanup::Threads { .. } => true,
            pon_ir::Cleanup::Observable { .. } => match what {
                What::Allocation(_) | What::Buffer(_) => false,
                What::Plan(..) | What::Stream(_) | What::Mend(..) | What::PutBack(..) => true,
                What::CopyBack(..) => true, // A destructor can read the new vector header.
                What::Value(_, t) | What::Fields(_, t) | What::Tail(_, _, _, t) | What::Made(_, _, t) | What::Rest(_, _, t) =>
                    self.tt.observable_drop(&self.c.vars, t),
            },
        };
        self.drops.push(Owned { what, on_panic, exits: vec![], gone: NONE, lasts: false, flight: false, top: false });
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
        let Some(i) = self.drops[..from].iter().rposition(|o| matches!(o.what, What::Value(q, _) if q == p)) else { return };
        for o in &mut self.drops[i + 1..] { o.exits.clear() }
        self.drops[i + 1..].rotate_left(from - i - 1);
    }
    /// The value there now belongs to something else.
    pub(super) fn disown(&mut self, p: Place) {
        let Some(i) = self.drops.iter().rposition(|o| matches!(o.what, What::Value(q, _) if q == p)) else { return };
        self.drops.remove(i);
        for o in &mut self.drops[i..] { o.exits.clear() }
    }
    /// Find the most recent owned value of type `bt` from `from` onwards.
    pub(super) fn owned_of_type(&self, from: usize, bt: Tv) -> Option<Place> {
        self.drops[from..].iter().rev().find_map(|o| match o.what {
            What::Value(q, t) if { let t = self.c.vars.settle(t); t == bt || self.tt.same(t, bt) } => Some(q),
            _ => None,
        })
    }
    /// Whether `(p, t)` is currently live in `self.drops`.
    pub(super) fn has_owned(&self, p: Place, t: Tv) -> bool {
        self.drops.iter().rev().any(|o| matches!(o.what, What::Value(q, qt) if q == p && { let qt = self.c.vars.settle(qt); qt == t || self.tt.same(qt, t) }))
    }
    /// End a scope: free what was added since `drops` had this length.
    pub(super) fn unwind(&mut self, base: usize) {
        let mut kept = vec![];
        while self.drops.len() > base {
            let Some(o) = self.drops.pop() else { break };
            if o.lasts { kept.push(Owned { exits: vec![], ..o }); continue }
            if !self.dead && o.gone != self.blocks.len() as u32 { self.free(o.what) }
            if self.cuts.is_some() { self.whole_again(o.what) }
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
            let mut leaving = vec![];
            while self.drops.len() > base && let Some(o) = self.drops.pop() { self.free(o.what); leaving.push(o) }
            leaving.reverse();
            return leaving;
        }
        for i in (base..self.drops.len()).rev() { self.free(self.drops[i].what) }
        self.drops.split_off(base)
    }
    /// Do the rest later, at `label`. The first `count` of `drops` are still there then.
    pub(super) fn delay(&mut self, label: Label, rest: Rest, count: usize) {
        let pad = if !self.cleanup || self.cleaning { None } else if count == self.drops.len() { self.pad() } else {
            self.drops[..count].iter().rfind(|o| o.on_panic).and_then(|o| o.exits.iter().find(|e| Some(e.0) == self.resume)).map(|e| e.1).or(self.beyond)
        };
        self.rest.push((label, self.depth, rest, pad))
    }
    /// Where a panic here goes, if it has to free something.
    pub(super) fn pad(&mut self) -> Option<Label> {
        if !self.drops.iter().rev().any(|o| o.on_panic) { return self.beyond }
        let resume = self.resume.unwrap_or_else(|| {
            let label = self.label();
            self.resume = Some(label);
            self.delay(label, Rest::Resume, 0);
            label
        });
        Some(self.way(0, resume))
    }
    /// Go to `to`, freeing the same on the way.
    pub(super) fn leave(&mut self, base: usize, to: Label) {
        let next = self.way_out(base, to);
        self.jump(next);
    }
    /// Where to jump from here, now, to get to `to` in that way. All jumps there share that code.
    pub(super) fn way_out(&mut self, base: usize, to: Label) -> Label {
        if self.dead || self.drops.len() <= base && self.resume.is_none() { return to }
        // What is freed on the way may panic too.
        if self.cleanup && !self.cleaning && self.drops.len() > base { self.pad(); }
        self.way(base, to)
    }
    fn way(&mut self, base: usize, to: Label) -> Label {
        let known = |l: &Self, i: usize| l.drops[i].exits.iter().find(|e| e.0 == to).map(|e| e.1);
        let first = (base..self.drops.len()).rev().find(|&i| known(self, i).is_some());
        let after = if Some(to) == self.resume { self.beyond.unwrap_or(to) } else { to };
        let mut next = first.and_then(|i| known(self, i)).unwrap_or(after);
        for i in first.map_or(base, |i| i + 1)..self.drops.len() {
            if Some(to) == self.resume && !self.drops[i].on_panic { continue }
            let label = self.label();
            // Something will jump to both, though that code comes later.
            self.expect(next);
            self.expect(label);
            self.drops[i].exits.push((to, label));
            let what = self.drops[i].what;
            if Some(to) == self.resume { self.delay(label, Rest::Cleanup(what, next), 0) }
            else { self.delay(label, Rest::Free(what, next), i) }
            next = label;
        }
        if self.cuts.is_some() && next != to && !self.dead { self.carry_out(base, to, next) }
        next
    }
    /// All ways to `to` share the code that frees something on the way there, so there it goes away in
    /// pieces if it does for one of them. What stays is known at `to` itself.
    #[cold]
    #[inline(never)]
    fn carry_out(&mut self, base: usize, to: Label, next: Label) {
        let Some(cuts) = &mut self.cuts else { return };
        let now = Rc::clone(&cuts.now);
        cuts.label(next).0 = true;
        let mut stay = vec![];
        for piece in now.iter() {
            let Some(i) = self.where_is(piece) else { continue };
            if i < base { stay.push(Rc::clone(piece)); continue }
            let Some(&(_, exit)) = self.drops[i].exits.iter().rev().find(|e| e.0 == to) else { continue };
            let Some(cuts) = &mut self.cuts else { return };
            let l = cuts.label(exit);
            l.0 = true;
            join(&mut l.1, std::slice::from_ref(piece));
        }
        if stay.is_empty() || self.is_placed(to) { return }
        if let Some(cuts) = &mut self.cuts { join(&mut cuts.label(to).1, &stay) }
    }
    /// Which entry of `drops` it is.
    fn where_is(&self, piece: &Piece) -> Option<usize> {
        let there = |o: &Owned| matches!(o.what, What::Value(p, t) if p == piece.at && { let t = self.c.vars.settle(t); t == piece.ty || self.tt.same(t, piece.ty) });
        let seen = piece.seen.get() as usize;
        if self.drops.get(seen).is_some_and(there) { return Some(seen) }
        let i = self.drops.iter().rposition(there)?;
        piece.seen.set(i as u32);
        Some(i)
    }
    pub(super) fn is_placed(&self, label: Label) -> bool { self.labels[label.0 as usize] < UNUSED }
    /// Something goes from here to `to`.
    #[cold]
    #[inline(never)]
    pub(super) fn carry(&mut self, to: Label) {
        if self.is_placed(to) { return }
        let Some(cuts) = &mut self.cuts else { return };
        if cuts.now.is_empty() { return }
        let now = Rc::clone(&cuts.now);
        let l = cuts.label(to);
        if l.0 { return }
        if l.1.is_empty() { l.1 = now } else if !Rc::ptr_eq(&l.1, &now) { join(&mut l.1, &now) }
    }
    /// Record a function-wide cut for declaration `decl`.
    pub(super) fn add_whole_cut(&mut self, decl: u32, cut: Cut) {
        let cuts = self.cuts.get_or_insert_default();
        let i = decl as usize;
        if cuts.whole.len() <= i { cuts.whole.resize(i + 1, None) }
        match &mut cuts.whole[i] {
            Some(old) => merge_cut_into(Rc::make_mut(old), cut),
            slot => *slot = Some(Rc::new(cut)),
        }
    }
    pub(super) fn whole_cut(&self, decl: u32) -> Option<Rc<Cut>> {
        self.cuts.as_ref()?.whole.get(decl as usize)?.clone()
    }
    /// On the way to `to` goes also what is cut like this.
    pub(super) fn carry_cut(&mut self, to: Label, p: Place, t: Tv, cut: Cut, all: Rc<Cut>) {
        let piece = Rc::new(Piece { at: p, ty: self.c.vars.settle(t), cut, all, seen: Cell::new(0) });
        join(&mut self.cuts.get_or_insert_default().label(to).1, &[piece]);
    }
    /// The code of `label` begins.
    #[cold]
    #[inline(never)]
    pub(super) fn arrive(&mut self, label: Label) {
        let Some(cuts) = &mut self.cuts else { return };
        cuts.now = cuts.at.get_mut(label.0 as usize).and_then(Option::take).map_or_else(Split::default, |l| l.1);
    }
    /// From here on, the value at `p` goes away in these pieces too.
    pub(super) fn set_cut(&mut self, p: Place, t: Tv, cut: Cut, all: Rc<Cut>) {
        let piece = Rc::new(Piece { at: p, ty: self.c.vars.settle(t), cut, all, seen: Cell::new(0) });
        join(&mut self.cuts.get_or_insert_default().now, &[piece]);
    }
    /// What goes away here, or begins, is in one piece from here on.
    #[cold]
    #[inline(never)]
    fn whole_again(&mut self, what: What) {
        let (Some(cuts), What::Value(p, t)) = (&mut self.cuts, what) else { return };
        let t = self.c.vars.settle(t);
        if let Some(i) = cuts.now.iter().rposition(|c| c.at == p && (c.ty == t || self.tt.same(c.ty, t))) { Rc::make_mut(&mut cuts.now).remove(i); }
    }
    /// After the code that frees something on the way out.
    pub(super) fn forget_cuts(&mut self) { if let Some(cuts) = &mut self.cuts { cuts.now = Split::default() } }

    // -------------------------------------------- Freeing and moving

    #[cold]
    pub(super) fn on_panic(&mut self, list: &[u32]) {
        if !self.cleanup { return }
        let mut at = [Place::Zero; 4];
        for (i, a) in list.iter().enumerate() { at[i] = self.place(*a, false) }
        let local = |p| if let Place::Locals(l) = p { Local(l) } else { unreachable!("on_panic takes variables") };
        self.own_what(match list.len() {
            2 => What::PutBack(at[0], self.ty(list[0]), local(at[1])),
            1 => What::Mend([local(at[0]); 4], 1),
            _ => What::Mend(at.map(local), 4),
        });
        // That is for the rest of the block, not only for this statement.
        if let Some(o) = self.drops.last_mut() { o.lasts = true }
    }
    /// If there may be other threads, all that one statement prints comes in one piece, with what a `fmt` of the program
    /// prints meanwhile. Its arguments are there already.
    pub(super) fn hold_stream(&mut self, op: u8) {
        if !pon_ir::threads() || op >= print::STRING || self.dead { return }
        let file = self.stream(if op == print::STDERR { "sys_lock_stderr" } else { "sys_lock_stdout" }, vec![]);
        let kept = self.new_local(Ty::Usize);
        self.emit(Inst::Set(kept, file));
        self.own_what(What::Stream(kept));
    }
    /// Release it here, though another way still has to.
    pub(super) fn release_stream(&mut self) {
        if let Some(&Owned { what: what @ What::Stream(_), .. }) = self.drops.last() { self.free(what) }
    }
    pub(super) fn let_stream(&mut self) {
        if let Some(Owned { what: What::Stream(_), .. }) = self.drops.last() { self.unwind(self.drops.len() - 1) }
    }
    fn stream(&mut self, name: &str, args: Vec<Value>) -> Value {
        let ret = if args.is_empty() { Ty::Usize } else { Ty::Unit };
        let callee = self.sigs.make(Made::Copy { of: crate::instance::std_item(name).unwrap().0, args: vec![] });
        self.run(callee, args, ret)
    }
    pub(super) fn free(&mut self, what: What) {
        match what {
            What::Value(p, t) => if self.cuts.is_none() || !self.drop_cut(p, t) { self.drop_value(p, t) },
            What::Plan(i) => { let plan = Rc::clone(&self.flags.plans[i as usize]); self.free_plan(&plan) }
            What::Fields(p, t) => self.drop_fields(p, t),
            What::Buffer(p) => self.free_buffer(p),
            What::CopyBack(slot, home, t) => { self.copy(slot, home, t); self.all_there(home, t) }
            What::Allocation(l) => {
                let v = self.emit(Inst::Get(l));
                self.emit(Inst::CallC { f: CFn::Free, args: vec![v] });
            }
            // Nothing of that is to be done on other ways.
            What::Mend(..) | What::PutBack(..) if !self.cleaning => {}
            What::Mend([to, from, start, end], count) => {
                let to = self.emit(Inst::Get(to));
                if count == 1 { self.emit(Inst::CallC { f: CFn::Free, args: vec![to] }); return }
                let [from, start, end] = [from, start, end].map(|l| self.emit(Inst::Get(l)));
                let n = self.plain(BinOp::Sub, Ty::Usize, end, start);
                self.emit(Inst::CallC { f: CFn::Memcpy, args: vec![to, from, n] });
            }
            What::PutBack(p, t, at) => {
                let at = self.emit(Inst::Get(at));
                self.copy(p, Place::Val(at, 0), t);
                self.forget(p, t);
            }
            What::Stream(file) => {
                let v = self.emit(Inst::Get(file));
                self.stream("sys_unlock", vec![v]);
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
        }
    }
    /// Free what is at a place that is written next. Then it is whole again.
    #[inline]
    pub(super) fn drop_place(&mut self, lhs: u32, p: Place, t: Tv) {
        if self.cuts.is_some() && self.drop_part(lhs, p, t) { return }
        self.drop_value(p, t);
    }
    /// Free a value in pieces, if it goes away like that here.
    #[cold]
    #[inline(never)]
    fn drop_cut(&mut self, p: Place, t: Tv) -> bool {
        let t = self.c.vars.settle(t);
        let Some(piece) = self.cuts.as_ref().and_then(|c| c.now.iter().rfind(|c| c.at == p && (c.ty == t || self.tt.same(c.ty, t)))).cloned() else { return false };
        let plan = self.plan_of(p, t, &piece.cut, &piece.all);
        self.free_plan(&plan);
        true
    }
    /// The same for a value or a part of one that is written next.
    #[cold]
    #[inline(never)]
    fn drop_part(&mut self, lhs: u32, p: Place, t: Tv) -> bool {
        let t = self.c.vars.settle(t);
        let Some((decl, steps)) = self.root_steps(lhs) else { return false };
        let root_ty = self.c.vars.settle(self.c.decls[decl as usize].ty);
        let root_p = self.own_place(self.homes[decl as usize], root_ty);
        let Some(now) = self.cuts.as_ref().map(|c| Rc::clone(&c.now)) else { return false };
        let mut found = None;
        for (i, piece) in now.iter().enumerate() {
            if piece.at != root_p || piece.ty != root_ty || self.where_is(piece).is_none() { continue }
            if steps.is_empty() {
                found = Some((piece.cut.clone(), (*piece.all).clone()));
                let Some(cuts) = &mut self.cuts else { break };
                Rc::make_mut(&mut cuts.now).remove(i);
            } else {
                let mut rest = piece.cut.clone();
                let Some((sub_cut, sub_all)) = take_cut_steps(&mut rest, &piece.all, &steps) else { continue };
                found = Some((sub_cut, sub_all));
                let Some(cuts) = &mut self.cuts else { break };
                let list = Rc::make_mut(&mut cuts.now);
                if rest.is_empty() { list.remove(i); } else { list[i] = Rc::new(Piece { cut: rest, all: Rc::clone(&piece.all), seen: piece.seen.clone(), ..**piece }) }
            }
            break;
        }
        let Some((cut, all)) = found else { return false };
        let plan = self.plan_of(p, t, &cut, &all);
        self.free_plan(&plan);
        true
    }
    #[cold]
    #[inline(never)]
    fn free_plan(&mut self, plan: &Plan) {
        match plan {
            Plan::Value(p, t) => self.drop_value(*p, *t),
            Plan::Array(items) | Plan::Fields(items) => self.free_plans(items),
            Plan::Box(p, t, cut, all) => {
                let Some(elem) = self.tt.boxed(*t) else { return self.drop_value(*p, *t) };
                self.if_set(*p, |l| {
                    let kept = l.new_local(Ty::Usize);
                    let at = l.word(*p, 0);
                    l.emit(Inst::Set(kept, at));
                    l.leads(*p, Place::Ptr(kept, 0));
                    let sub = l.plan_of(Place::Ptr(kept, 0), elem, cut, all);
                    l.making(What::Allocation(kept), |l| l.free_plan(&sub));
                    let at = l.emit(Inst::Get(kept));
                    l.emit(Inst::CallC { f: CFn::Free, args: vec![at] });
                });
            }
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
                self.branch_ways(*p, &shape, cases);
                for (label, way, (first, count)) in ways {
                    self.place_label(label);
                    if let Some((_, sub)) = custom.iter().find(|(w, _)| *w == way) {
                        self.free_plan(sub);
                    } else {
                        let all: Vec<_> = (first..first + count).map(|i| { let (p, t) = self.field(*p, *t, i); Plan::Value(p, t) }).collect();
                        self.free_plans(&all);
                    }
                    self.jump(done);
                }
                self.place_label(done);
            }
        }
    }
    /// These go away in this order, also if one of them panics.
    fn free_plans(&mut self, all: &[Plan]) {
        if !self.cleanup || self.cleaning { for p in all { self.free_plan(p) } return }
        let base = self.drops.len();
        for p in all.iter().rev() {
            if let Plan::Value(p, t) = p { self.own_still(*p, *t); continue }
            self.flags.plans.push(Rc::new(p.clone()));
            self.own_what(What::Plan(self.flags.plans.len() as u32 - 1));
        }
        self.unwind(base);
    }
    /// Free what the value at `p`, which outlasts this block, owns.
    pub(super) fn drop_value(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if self.dead || !self.tt.owns(&self.c.vars, t) { return }
        self.if_there(p, t, |l| l.drop_there(p, t))
    }
    fn drop_there(&mut self, p: Place, t: Tv) {
        if self.is_apart(p, t) { return self.drop_apart(p, t) }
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
                for i in (0..d.len).rev() { self.own_still(Self::element(p, e, i), elem) }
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
            None if self.has_own(t, Known::Drop) && !self.is_marked(t) => self.if_set(p, |l| { l.ask_trait(Known::Drop, "drop", t, &[p], None); }),
            None if matches!(p, Place::Locals(_)) && !self.is_marked(t) && !(self.cleaning && self.tt.observable_drop(&self.c.vars, t)) => self.drop_fields(p, t),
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
    /// Has it an `impl Drop` in the program?
    pub(super) fn is_marked(&self, t: Tv) -> bool { self.tt.as_struct(t).is_some_and(|s| s.marked()) }
    /// The byte of a value without fields.
    pub(super) fn set_mark(&mut self, p: Place, shape: &Shape) {
        if !shape.mark { return }
        let v = self.constant(Ty::U8, 1);
        self.store(p, Ty::U8, v);
    }
    pub(super) fn drop_fields(&mut self, p: Place, t: Tv) {
        if let Some(elem) = self.tt.taken_from(&self.c.vars, t) { return self.drop_rest(p, t, elem) }
        self.for_ways(p, t, |l, ty| l.tt.owns(&l.c.vars, ty), |l, (first, count)| {
            if l.cleanup && !l.cleaning {
                let base = l.drops.len();
                for i in (first..first + count).rev() {
                    let (p, t) = l.field(p, t, i);
                    l.own_still(p, t);
                }
                return l.unwind(base);
            }
            for i in first..first + count {
                let (p, t) = l.field(p, t, i);
                l.drop_value(p, t);
            }
        });
    }
    /// Free the elements that an iterator over a vector or an array has not given yet, and the memory.
    fn drop_rest(&mut self, p: Place, t: Tv, elem: Tv) {
        let p = self.in_memory(p, t);
        let ((of, vec), (at, _), (end, _)) = (self.field(p, t, 0), self.field(p, t, 1), self.field(p, t, 2));
        let all = Local(self.locals.len() as u32);
        for _ in 0..4 { self.new_local(Ty::Usize); }
        let keep = |l: &mut Self, i: u32, from: Place| { let v = l.word(from, 0); l.emit(Inst::Set(Local(all.0 + i), v)); };
        keep(self, 2, end);
        keep(self, 3, at);
        let next = Local(all.0 + 3);
        if self.tt.kind(vec) == Some(Kind::Array) { return self.drop_elements(of, Held::Local(next), Held::Local(Local(all.0 + 2)), elem) }
        for i in 0..2 { keep(self, i, Self::part(of, 8 * i, i)) }
        // One that was moved away has no memory.
        self.if_set(Place::Locals(all.0 + 1), |l| l.free(What::Rest(all.0, next, elem)));
    }
    /// Do something with the parts of a value, given by the first and how many there are. If
    /// it has variants, only with those with a part that is `wanted`, each in a block of its own.
    pub(super) fn for_ways(&mut self, p: Place, t: Tv, wanted: impl Fn(&Self, Tv) -> bool, mut each: impl FnMut(&mut Self, (u32, u32))) {
        self.tt.touch_parts(t);
        let shape = self.shape(t);
        if let Coding::One(way) = shape.coding {
            if let Some(&way) = shape.ways.get(way as usize) { each(self, way) }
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
        self.branch_ways(p, &shape, cases);
        for (label, way) in ways {
            self.place_label(label);
            each(self, way);
            self.jump(done);
        }
        self.place_label(done);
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
        if self.cuts.is_some() { self.cut_forgotten(p, t) }
        if self.tt.is_silent(&self.c.vars, t) { return self.gone(p, t) }
        self.forget_parts(p, t);
    }
    pub(super) fn forget_parts(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if !self.tt.owns(&self.c.vars, t) { return }
        if t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            // Nothing in it says that. Where this is so, nobody looks.
            if self.is_marked(t) { return }
            if self.has_own(t, Known::Drop) {
                let zero = self.constant(Ty::Usize, 0);
                return self.set_word(p, 0, zero);
            }
            return self.forget_way(p, t, &shape);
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
        for (off, number) in owners {
            let mut args = vec![self.address(Self::part(p, off, 0)), self.constant(Ty::Usize, d.len), self.constant(Ty::Usize, e.size)];
            let Some((n, ty)) = number else { self.run(f::forget, args, Ty::Unit); continue };
            args.extend([self.constant(Ty::U64, n), self.constant(Ty::Usize, ty.size() as u64)]);
            self.run(f::forget_as, args, Ty::Unit);
        }
    }
    /// Offsets of what says whether the Strings, vectors and the like in a value own something, of all variants. Zero says
    /// no, or that number for an enum with values that cannot say it.
    fn owners(&self, t: Tv, off: u32, out: &mut Vec<(u32, Option<(u64, Ty)>)>) {
        let t = self.c.vars.settle(t);
        if self.is_marked(t) { return }
        if self.has_own(t, Known::Drop) { out.push((off, None)) } else if t >= STRUCT && t < DEF || self.tt.is_compound(t) {
            let shape = self.shape(t);
            let mut parts = 0..shape.parts.len();
            if shape.tag != Ty::Unit && self.tt.has_droppers() && shape.parts.iter().any(|f| self.tt.is_silent(&self.c.vars, f.ty)) {
                let Some((number, way)) = self.tt.says_gone(&self.c.vars, &shape) else { return };
                out.push((off + shape.tag_at.0, Some((number, shape.tag))));
                parts = way.map_or(0..0, |w| { let (first, count) = shape.ways[w as usize]; first as usize..(first + count) as usize });
            }
            for f in &shape.parts[parts] { self.owners(f.ty, off + f.off, out) }
        } else if let Some(d) = self.tt.get(t) {
            match d.kind {
                Kind::Array => { let e = self.layout(d.elem); for i in 0..d.len { self.owners(d.elem, off + (i * e.size) as u32, out) } }
                Kind::Vec | Kind::String => out.push((off + 8, None)),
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
        if whole { self.copy(from, to, t) } else { let shape = self.shape(t); self.set_mark(to, &shape) }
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
        if t == other && let Some(way) = self.only_way(t) { return self.equal_at_once(a, b, t, way) }
        let (a, b) = (self.stable(a, CF), self.stable(b, CF));
        self.joined(|l, no| l.compare(a, b, (t, other), no, ne))
    }
    /// Of an enum that is small enough to compare without branches: the only variant that has something in it.
    fn only_way(&self, t: Tv) -> Option<u32> {
        if t < STRUCT || !self.tt.is_compound(t) && self.tt.as_struct(t).is_none() || self.layout(t).scalars > BY_SCALARS || self.tt.custom(&self.c.vars, t, Known::PartialEq) { return None }
        let shape = self.shape(t);
        if shape.tag == Ty::Unit { return None }
        let has = |w: &(u32, u32)| shape.parts[w.0 as usize..][..w.1 as usize].iter().any(|p| self.layout(p.ty).scalars > 0);
        let way = shape.ways.iter().position(has)?;
        (!shape.ways[way + 1..].iter().any(has) && shape.parts.iter().all(|p| self.is_flat(p.ty))).then_some(way as u32)
    }
    /// The tags are the same, and they say that there is nothing more, or that is the same too.
    fn equal_at_once(&mut self, a: Place, b: Place, t: Tv, way: u32) -> Value {
        let (a, b, shape) = (self.once(a), self.once(b), self.shape(t));
        let list = self.scalars(t);
        let one = |l: &mut Self, i: usize| {
            let (ty, off) = list[i];
            let (a, b) = (l.load(Self::part(a, off, i as u32), ty), l.load(Self::part(b, off, i as u32), ty));
            l.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b })
        };
        let tag = shape.tag_at.1 as usize;
        let same = one(self, tag);
        let rest: Vec<Value> = (0..list.len()).filter(|i| *i != tag).map(|i| one(self, i)).collect();
        let Some(all) = rest.into_iter().reduce(|x, y| self.plain(BinOp::And, Ty::Bool, x, y)) else { return same };
        let there = self.is_way(b, &shape, way);
        let none = self.emit(Inst::Not { ty: Ty::Bool, a: there });
        let all = self.plain(BinOp::Or, Ty::Bool, none, all);
        self.plain(BinOp::And, Ty::Bool, same, all)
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
        if s == t && (self.is_flat(s) && (l.scalars <= SHORT || self.dense(s) == Some(l.size)) || self.only_way(s).is_some()) {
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
        let shape = self.shape(s);
        if shape.tag != Ty::Unit {
            let cond = self.same_way(a, b, &shape);
            self.or_else(cond, no);
        }
        // `#[derive(PartialEq)]` in rustc compares fields whose written type is a
        // primitive number, `bool`, `char`, or a reference to one before the rest.
        let written: Option<Vec<bool>> = self.tt.as_struct(s).and_then(|st| match self.sigs.signature(st.sym) {
            Some(Sig::Struct(d)) => Some(match &d.variants {
                Some(vs) => vs.iter().flat_map(|v| v.fields.iter()).map(|f| f.plain_prim).collect(),
                None => d.fields.iter().map(|f| f.plain_prim).collect(),
            }),
            _ => None,
        });
        self.for_ways(a, s, |l, ty| l.layout(ty).scalars > 0 || l.tt.custom(&l.c.vars, ty, Known::PartialEq), |l, (first, count)| {
            if let Some(flags) = &written && count > 1
                && (first..first + count).any(|i| flags.get(i as usize) == Some(&true))
                && (first..first + count).any(|i| flags.get(i as usize) != Some(&true))
            {
                for want in [true, false] {
                    for i in first..first + count {
                        if (flags.get(i as usize) == Some(&true)) != want { continue }
                        let ((x, f), (y, g)) = (l.field(a, s, i), l.field(b, t, i));
                        l.compare(x, y, (f, g), no, ne);
                    }
                }
                return;
            }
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
            if shape.varies() || shape.mark { return None }
            return shape.parts.iter().map(|f| self.dense(f.ty)).sum::<Option<u64>>().map(|n| n + if shape.is_tagged() { shape.tag.size() as u64 } else { 0 });
        }
        if let Some(d) = self.tt.get(t) {
            return match d.kind { Kind::Array => Some(self.dense(d.elem)? * d.len), Kind::Fault => Some(1), _ => None };
        }
        (!is_float_ty(t)).then(|| self.layout(t).size)
    }
}

impl Cuts {
    fn label(&mut self, l: Label) -> &mut (bool, Split) {
        let i = l.0 as usize;
        if self.at.len() <= i { self.at.resize_with(i + 1, || None) }
        self.at[i].get_or_insert_default()
    }
}
/// Take the sub-cut at `steps` out of `cut`, along with its matching function-wide sub-cut in `all`.
pub(super) fn take_cut_steps(cut: &mut Cut, all: &Cut, steps: &[Up]) -> Option<(Cut, Cut)> {
    let (&first, rest) = steps.split_first()?;
    match (cut, first) {
        (Cut::Fields(list), Up::Field(f)) => {
            let i = list.binary_search_by_key(&f, |&(ef, _)| ef).ok()?;
            let all_sub = match all {
                Cut::Fields(af) => af.binary_search_by_key(&f, |&(ef, _)| ef).ok().map(|ai| &af[ai].1),
                _ => None,
            };
            if rest.is_empty() {
                let taken = list.remove(i).1;
                let all_taken = all_sub.cloned().unwrap_or_else(|| taken.clone());
                return Some((taken, all_taken));
            }
            let found = take_cut_steps(&mut list[i].1, all_sub.unwrap_or(&Cut::All), rest);
            if found.is_some() && list[i].1.is_empty() { list.remove(i); }
            found
        }
        (c @ Cut::Box(_), Up::Boxed) => {
            let all_sub = match all { Cut::Box(s) => Some(s.as_ref()), _ => None };
            if rest.is_empty() {
                let Cut::Box(taken) = std::mem::replace(c, Cut::Fields(vec![])) else { unreachable!() };
                let all_taken = all_sub.cloned().unwrap_or_else(|| (*taken).clone());
                return Some((*taken, all_taken));
            }
            let Cut::Box(sub) = c else { unreachable!() };
            let found = take_cut_steps(sub, all_sub.unwrap_or(&Cut::All), rest);
            if found.is_some() && sub.is_empty() { *c = Cut::Fields(vec![]); }
            found
        }
        _ => None,
    }
}
/// Where ways meet, a value goes away in the pieces of both.
fn join(list: &mut Split, more: &[Rc<Piece>]) {
    for (i, new) in more.iter().enumerate() {
        if list.get(i).is_some_and(|old| Rc::ptr_eq(old, new)) { continue }
        match list.iter().rposition(|old| old.at == new.at && old.ty == new.ty) {
            Some(i) if Rc::ptr_eq(&list[i], new) => {}
            Some(i) => {
                let cut = merge_cut(list[i].cut.clone(), new.cut.clone());
                let all = if Rc::ptr_eq(&list[i].all, &new.all) {
                    Rc::clone(&list[i].all)
                } else {
                    Rc::new(merge_cut((*list[i].all).clone(), (*new.all).clone()))
                };
                Rc::make_mut(list)[i] = Rc::new(Piece { cut, all, seen: new.seen.clone(), ..**new });
            }
            None => Rc::make_mut(list).push(Rc::clone(new)),
        }
    }
}
