//! What says whether a value with an `impl Drop` of the program is still there. It has no room for that itself, so
//! a flag beside the variable is set when it is moved away. All others say it themselves: a String without memory, a
//! variant without values.
use super::*;

/// A value may have as many of such flags.
const MOST_FLAGS: u64 = 256;
/// Where it is, whatever address is used for it: kind and number of the base, and the distance.
type Spot = (u8, u32, u32);
/// The base is what a `Box` leads to; the number is that of the `Box` in `Flags::boxes`.
const IN_BOX: u8 = 5;

pub(super) struct Flag { at: Spot, ty: Tv, local: Local, set: bool }
/// How a function is lowered, see `Flags::parts`.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Apart { pub(super) parts: bool, pub(super) deep: u32 }
/// Few functions have any of these.
pub(super) struct Lists {
    all: Vec<Flag>,
    /// The blocks that end with a test of a flag, and which. If it is never set, they need none.
    tests: Vec<(u32, u32)>,
    boxes: Vec<Spot>,
    /// Which locals (3) and values (4) have the address of what a `Box` leads to, and which `Box` that is.
    inside: Vec<(u8, u32, u32)>,
    /// The locals with addresses of values that belong to this function.
    bases: Vec<u32>,
    /// The instructions whose panic goes somewhere, and where to.
    pub(super) sites: Vec<(u32, Label)>,
    /// Plans that parts of values go away by, see `What::Plan`.
    pub(super) plans: Vec<Rc<Plan>>,
}
#[derive(Default)]
pub(super) struct Flags {
    lists: Option<Box<Lists>>,
    /// Parts of these values are moved away, so they go away part by part. Each type with an `impl Drop`, of which no part
    /// can be moved, has a flag then, and what is made of them has none. That is found out by lowering the function as if it
    /// was not so. `deep`: so many times there is a `Box` between a value and such a part.
    pub(super) how: Apart,
    pub(super) found: Apart,
    pub(super) too_long: bool,
    /// Nothing is moved away here.
    pub(super) none: bool,
}

const EMPTY: &Lists = &Lists { all: Vec::new(), tests: Vec::new(), boxes: Vec::new(), inside: Vec::new(), bases: Vec::new(), sites: Vec::new(), plans: Vec::new() };
impl std::ops::Deref for Flags {
    type Target = Lists;
    fn deref(&self) -> &Lists { self.lists.as_deref().unwrap_or(EMPTY) }
}
impl std::ops::DerefMut for Flags {
    fn deref_mut(&mut self) -> &mut Lists { self.lists.get_or_insert_with(|| Box::new(Lists { all: vec![], tests: vec![], boxes: vec![], inside: vec![], bases: vec![], sites: vec![], plans: vec![] })) }
}
impl Flags {
    pub(super) fn by(how: Apart) -> Flags { Flags { how, ..Flags::default() } }
}

impl Lower<'_, '_, '_> {
    fn spot_of(&self, p: Place) -> Option<Spot> {
        let inside = |kind, n, off| self.flags.inside.iter().rev().find(|i| (i.0, i.1) == (kind, n)).map(|i| (IN_BOX, i.2, off));
        match p {
            Place::Zero => None,
            Place::Locals(l) => Some((1, l, 0)),
            Place::Slot(s, off) => Some((2, s.0, off)),
            Place::Ptr(l, off) => inside(3, l.0, off).or_else(|| self.flags.bases.contains(&l.0).then_some((3, l.0, off))),
            Place::Val(v, off) => inside(4, v.0, off),
        }
    }
    /// What is at `to` belongs to the `Box` at `from`.
    pub(super) fn leads(&mut self, from: Place, to: Place) {
        if !self.tt.has_droppers() { return }
        let Some(spot) = self.spot_of(from) else { return };
        let id = self.flags.boxes.iter().position(|b| *b == spot).unwrap_or_else(|| { self.flags.boxes.push(spot); self.flags.boxes.len() - 1 }) as u32;
        self.leads_too(id, to);
    }
    fn leads_too(&mut self, id: u32, to: Place) {
        let new = match to { Place::Ptr(l, _) => (3, l.0, id), Place::Val(v, _) => (4, v.0, id), _ => return };
        if !self.flags.inside.contains(&new) { self.flags.inside.push(new) }
    }
    /// The address in `v` is in that local now.
    pub(super) fn leads_as(&mut self, v: Value, l: Local) {
        if let Some(id) = self.flags.inside.iter().rev().find(|i| (i.0, i.1) == (4, v.0)).map(|i| i.2) { self.leads_too(id, Place::Ptr(l, 0)) }
    }
    /// How many times there is a `Box` between that and a value of this function.
    fn depth_of(&self, mut s: Spot) -> u32 {
        let mut n = 0;
        while s.0 == IN_BOX { n += 1; s = self.flags.boxes[s.1 as usize] }
        n
    }
    /// Is that in what the value of type `t` at `of` has by value or in a `Box`?
    fn within(&self, mut s: Spot, of: Spot, t: Tv) -> bool {
        let l = self.layout(t);
        loop {
            let here = if s.0 == 1 { of.0 == 1 && (of.1 as u64..of.1 as u64 + l.scalars).contains(&(s.1 as u64)) }
                else { (s.0, s.1) == (of.0, of.1) && (of.2 as u64..of.2 as u64 + l.size).contains(&(s.2 as u64)) };
            if here { return true }
            if s.0 != IN_BOX { return false }
            s = self.flags.boxes[s.1 as usize];
        }
    }
    fn flag_of(&mut self, at: Spot, t: Tv) -> u32 {
        let known = self.flags.all.iter().position(|f| f.at == at && (f.ty == t || self.tt.same(f.ty, t)));
        known.unwrap_or_else(|| {
            let local = self.new_local(Ty::Bool);
            self.flags.all.push(Flag { at, ty: t, local, set: false });
            self.flags.all.len() - 1
        }) as u32
    }
    fn set_flag(&mut self, f: u32, gone: bool) {
        let v = self.constant(Ty::Bool, gone as u64);
        self.emit(Inst::Set(self.flags.all[f as usize].local, v));
        self.flags.all[f as usize].set |= gone;
    }
    /// The pieces of an array go away one by one if a pattern takes some of them.
    pub(super) fn cut_apart(&mut self) { self.flags.how.parts |= self.cuts.is_some() && self.tt.has_droppers() }
    /// Have the parts of what is there flags, and not the whole?
    fn is_split(&self, at: Spot) -> bool { self.flags.how.parts && self.depth_of(at) <= self.flags.how.deep }
    /// Of what cannot say it: is that never taken apart, so that one flag is enough? So is an enum with several variants, of which only one is there.
    fn is_piece(&self, t: Tv) -> bool {
        self.is_marked(t) || self.tt.taken_from(&self.c.vars, t).is_some()
            || (self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) || self.tt.kind(t) == Some(Kind::Result)) && self.shape(t).tag != Ty::Unit
    }
    /// How many flags has it by value?
    fn flag_count(&self, t: Tv) -> u64 {
        let t = self.c.vars.settle(t);
        if !self.tt.is_silent(&self.c.vars, t) { return 0 }
        if self.is_piece(t) { return 1 }
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) { return self.flag_count(d.elem).saturating_mul(d.len) }
        self.shape(t).parts.iter().fold(0, |n, f| n.saturating_add(self.flag_count(f.ty)))
    }
    /// Do something with each of these, and with what can say it itself.
    fn each_piece(&mut self, p: Place, t: Tv, then: &mut impl FnMut(&mut Self, Place, Tv, bool)) {
        let t = self.c.vars.settle(t);
        if !self.tt.owns(&self.c.vars, t) { return }
        let silent = self.tt.is_silent(&self.c.vars, t);
        if !silent || self.is_piece(t) { return then(self, p, t, silent) }
        if let Some((elem, len)) = self.tt.get(t).filter(|d| d.kind == Kind::Array).map(|d| (d.elem, d.len)) {
            let e = self.layout(elem);
            for i in 0..len { self.each_piece(Self::element(p, e, i), elem, then) }
            return
        }
        for i in 0..self.shape(t).parts.len() as u32 {
            let (p, t) = self.field(p, t, i);
            self.each_piece(p, t, then);
        }
    }
    /// A value begins there.
    pub(super) fn begins(&mut self, p: Place, t: Tv) {
        if self.dead || self.flags.none || !self.tt.has_droppers() { return }
        if let Place::Ptr(l, _) = p && !self.flags.bases.contains(&l.0) { self.flags.bases.push(l.0) }
        let t = self.c.vars.settle(t);
        let Some(at) = self.spot_of(p) else { return };
        if self.is_split(at) {
            if self.flag_count(t) > MOST_FLAGS { self.flags.too_long = true; return }
            self.each_piece(p, t, &mut |l, p, t, silent| if silent && let Some(at) = l.spot_of(p) { l.flag_of(at, t); });
        } else if self.tt.is_silent(&self.c.vars, t) { self.flag_of(at, t); }
        self.all_there(p, t);
    }
    /// Whatever was moved out of that, it is complete again.
    pub(super) fn all_there(&mut self, p: Place, t: Tv) {
        if self.dead || self.flags.all.is_empty() { return }
        let Some(at) = self.spot_of(p) else { return };
        for f in 0..self.flags.all.len() { if self.within(self.flags.all[f].at, at, t) { self.set_flag(f as u32, false) } }
    }
    /// The value there, which cannot say it itself, was moved away.
    pub(super) fn gone(&mut self, p: Place, t: Tv) {
        if self.flags.none { return }
        let Some(at) = self.spot_of(p) else { return };
        if self.is_split(at) {
            if self.flag_count(t) > MOST_FLAGS { self.flags.too_long = true; return }
            return self.each_piece(p, t, &mut |l, p, t, silent| {
                let Some(at) = l.spot_of(p).filter(|_| silent) else { return l.forget_parts(p, t) };
                let f = l.flag_of(at, t);
                l.set_flag(f, true);
            });
        }
        let part = at.0 == IN_BOX || self.drops.iter().any(|o| o.has_part(|q, whole| {
            let whole = self.c.vars.settle(whole);
            (q, whole) != (p, t) && !(q == p && self.tt.same(whole, t)) && self.spot_of(q).is_some_and(|q| self.within(at, q, whole))
        }));
        if part { self.flags.found = Apart { parts: true, deep: self.flags.found.deep.max(self.depth_of(at)) } }
        let f = self.flag_of(at, t);
        self.set_flag(f, true);
    }
    /// Do something with the value there if it is.
    pub(super) fn if_there(&mut self, p: Place, t: Tv, then: impl FnOnce(&mut Self)) {
        let known = !self.flags.none && self.tt.is_silent(&self.c.vars, t);
        let Some(at) = known.then(|| self.spot_of(p)).flatten().filter(|at| !self.is_split(*at) || self.is_piece(t)) else { return then(self) };
        let f = self.flag_of(at, t);
        let (gone, there, done) = (self.label(), self.label(), self.label());
        let cond = self.emit(Inst::Get(self.flags.all[f as usize].local));
        self.flags.tests.push((self.blocks.len() as u32, f));
        self.end(Term::Branch { cond, then: gone, els: there });
        self.place_label(gone);
        self.set_flag(f, false);
        self.jump(done);
        self.place_label(there);
        then(self);
        self.jump(done);
        self.place_label(done);
    }
    /// Does that go away part by part, because some may be gone?
    pub(super) fn is_apart(&self, p: Place, t: Tv) -> bool {
        self.flags.how.parts && !self.flags.none && self.spot_of(p).is_some_and(|s| self.has_silent(t, self.flags.how.deep.saturating_sub(self.depth_of(s)), true))
    }
    /// Is there something in it that cannot say itself whether it is there?
    fn has_silent(&self, t: Tv, deep: u32, top: bool) -> bool {
        let t = self.c.vars.settle(t);
        if t < STRUCT || !self.tt.owns(&self.c.vars, t) { return false }
        if let Some(s) = self.tt.as_struct(t) {
            if s.marked() { return !top }
            if let Some(of) = self.tt.boxed(t) { return deep > 0 && !self.tt.is_unsized(of) && self.has_silent(of, deep - 1, false) }
            if self.has_own(t, Known::Drop) || self.tt.taken_from(&self.c.vars, t).is_some() { return !top && self.tt.is_silent(&self.c.vars, t) }
        } else if let Some(d) = self.tt.get(t) && !d.kind.is_compound() {
            return d.kind == Kind::Array && self.has_silent(d.elem, deep, false);
        }
        self.shape(t).parts.iter().any(|f| self.has_silent(f.ty, deep, false))
    }
    /// Free a value part by part.
    pub(super) fn drop_apart(&mut self, p: Place, t: Tv) {
        if let Some(of) = self.tt.boxed(t) {
            return self.if_set(p, |l| {
                let kept = l.new_local(Ty::Usize);
                let at = l.word(p, 0);
                l.emit(Inst::Set(kept, at));
                l.leads(p, Place::Ptr(kept, 0));
                l.making(What::Allocation(kept), |l| l.drop_value(Place::Ptr(kept, 0), of));
                let at = l.emit(Inst::Get(kept));
                l.emit(Inst::CallC { f: CFn::Free, args: vec![at] });
            });
        }
        let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) else { return self.drop_fields(p, t) };
        if d.len > MOST_FLAGS || self.flag_count(t) > MOST_FLAGS { self.flags.too_long = true; return }
        let (e, elem) = (self.layout(d.elem), self.c.vars.settle(d.elem));
        if !self.cleanup || self.cleaning { for i in 0..d.len { self.drop_value(Self::element(p, e, i), elem) } return }
        let base = self.drops.len();
        for i in (0..d.len).rev() { self.own_still(Self::element(p, e, i), elem) }
        self.unwind(base);
    }
    /// Tests of flags that are never set need not be there.
    pub(super) fn no_tests(&mut self) {
        for &(block, f) in &self.flags.tests {
            if self.flags.all[f as usize].set { continue }
            if let Some(b) = self.blocks.get_mut(block as usize) && let Term::Branch { els, .. } = b.term { b.term = Term::Jump(els) }
        }
    }
    /// How much of a value has to be said to be gone when `part` of the one at `whole` is moved away. A variant with
    /// nothing else to free can say it itself. Gives whether something is still to be done for the part.
    pub(super) fn let_go(&mut self, whole: Place, t: Tv, part: Tv, moved: bool) -> bool {
        if !moved || self.cuts.is_some() || !self.tt.is_silent(&self.c.vars, part) { return moved }
        self.forget(whole, t);
        false
    }
    /// The same before the part, which lies at `from`, is read. Gives where it is then as well: what says that the
    /// whole is gone may be written over it, as the length of a `String` that another variant has there, or a number
    /// that has its place in the part itself.
    pub(super) fn let_go_first(&mut self, whole: Place, t: Tv, (from, part): (Place, Tv), moved: bool) -> (Place, bool) {
        if !moved || self.cuts.is_some() || !self.tt.is_silent(&self.c.vars, part) { return (from, moved) }
        let shape = self.shape(t);
        let way = self.tt.says_gone(&self.c.vars, &shape).and_then(|(_, way)| shape.ways.get(way? as usize).copied());
        let covers = matches!(shape.coding, Coding::Niche { .. }) || way.is_some_and(|(first, count)| shape.parts[first as usize..][..count as usize].iter().any(|p| self.tt.owns(&self.c.vars, p.ty)));
        let at = if covers { let aside = self.new_place(part, false); self.copy(from, aside, part); aside } else { from };
        self.forget(whole, t);
        (at, false)
    }
}
