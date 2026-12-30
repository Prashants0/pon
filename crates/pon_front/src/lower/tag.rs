//! Which variant a value is: reading that, writing it, and going where it leads. See `layout`.
use super::*;
use crate::layout::highest;

impl Lower<'_, '_, '_> {
    /// The scalar that says which variant the value at `p` is.
    fn load_tag(&mut self, p: Place, shape: &Shape) -> Value { self.load(Self::part(p, shape.tag_at.0, shape.tag_at.1), shape.tag) }
    pub(super) fn store_tag(&mut self, p: Place, shape: &Shape, number: u64) {
        let v = self.constant(shape.tag, number);
        self.store(Self::part(p, shape.tag_at.0, shape.tag_at.1), shape.tag, v);
    }
    /// Is the value at `p` this variant?
    pub(super) fn is_way(&mut self, p: Place, shape: &Shape, way: u32) -> Value {
        let (number, op) = match shape.coding {
            Coding::One(only) => return self.constant(Ty::Bool, (only == way) as u64),
            Coding::Tag { .. } => (way as u64, CmpOp::Eq),
            Coding::Niche { start, count: 1, data, .. } if way == data => (start, CmpOp::Ne),
            Coding::Niche { start, count, data, .. } if way == data => {
                let a = self.load_tag(p, shape);
                let v = self.is_between(shape.tag, a, start as i128, start as i128 + count as i128 - 1);
                return self.emit(Inst::Not { ty: Ty::Bool, a: v });
            }
            Coding::Niche { .. } => match shape.number(way) { Some(n) => (n, CmpOp::Eq), None => return self.constant(Ty::Bool, 0) },
        };
        let (a, b) = (self.load_tag(p, shape), self.constant(shape.tag, number));
        self.emit(Inst::Cmp { op, ty: shape.tag, a, b })
    }
    /// Whether an `Option` is a `Some`, or a `Result` an `Err`.
    pub(super) fn second(&mut self, p: Place, t: Tv) -> Value {
        let shape = self.shape(t);
        match shape.coding {
            // Without other numbers, not 0 is as good as 1.
            Coding::Tag { .. } => { let (a, b) = (self.load_tag(p, &shape), self.constant(shape.tag, 0)); self.emit(Inst::Cmp { op: CmpOp::Ne, ty: shape.tag, a, b }) }
            _ => self.is_way(p, &shape, 1),
        }
    }
    /// Write which variant is at `p`, where all that belongs to it already is or comes next.
    pub(super) fn put_way(&mut self, p: Place, shape: &Shape, way: u32) { if let Some(n) = shape.number(way) { self.store_tag(p, shape, n) } }
    /// Has the variant with data only something that begins with an address, whose niche is in that?
    fn is_sane(&self, shape: &Shape) -> bool {
        let Coding::Niche { data, .. } = shape.coding else { return false };
        let (first, 1) = shape.ways[data as usize] else { return false };
        let t = shape.parts[first as usize].ty;
        self.tt.is_ref(t) || matches!(self.tt.kind(t), Some(Kind::RefStr | Kind::Vec | Kind::String)) || self.tt.boxed(t).is_some()
    }
    /// The variant with data has just been written: its address is no niche.
    pub(super) fn vouch(&mut self, p: Place, shape: &Shape, way: u32) {
        // In memory only what the optimizer often finds again: what has more words comes there from elsewhere as a whole.
        if p == Place::Zero || !matches!(p, Place::Locals(_)) && shape.layout.scalars > 2 || shape.number(way).is_some() || !self.is_sane(shape) { return }
        let at = Self::part(p, shape.tag_at.0, shape.tag_at.1);
        let v = self.load(at, shape.tag);
        let v = self.emit(Inst::Cast { from: Ty::Usize, to: Ty::Usize, a: v });
        self.store(at, shape.tag, v);
    }
    /// The same for the second of two variants if `cond` holds and otherwise the first. What the one with data has is there already.
    pub(super) fn put_second(&mut self, p: Place, shape: &Shape, cond: Value) {
        let at = Self::part(p, shape.tag_at.0, shape.tag_at.1);
        let v = match shape.coding {
            Coding::One(_) => return,
            Coding::Tag { .. } => self.emit(Inst::Cast { from: Ty::Bool, to: shape.tag, a: cond }),
            Coding::Niche { start, data, .. } => {
                let sane = self.is_sane(shape);
                let v = self.load(at, shape.tag);
                let (v, out) = (self.keep_as(v, shape.tag), self.new_local(shape.tag));
                let n = self.constant(shape.tag, start);
                self.emit(Inst::Set(out, n));
                let (there, join) = (self.label(), self.label());
                self.end(if data == 1 { Term::Branch { cond, then: there, els: join } } else { Term::Branch { cond, then: join, els: there } });
                self.place_label(there);
                let v = self.take(v);
                let v = if sane { self.emit(Inst::Cast { from: Ty::Usize, to: Ty::Usize, a: v }) } else { v };
                self.emit(Inst::Set(out, v));
                self.jump(join);
                self.place_label(join);
                self.emit(Inst::Get(out))
            }
        };
        self.store(at, shape.tag, v);
    }
    /// Go where the variant of the value at `p` leads to. The cases are numbers of variants, without a gap from 0 on, but the
    /// last may end beyond. A value that was moved away goes where that ends.
    pub(super) fn branch_ways(&mut self, p: Place, shape: &Shape, cases: Vec<(i128, i128, Label)>) {
        let of = |way: u32| cases.iter().find(|c| c.0 <= way as i128 && way as i128 <= c.1).map_or(cases[cases.len() - 1].2, |c| c.2);
        match shape.coding {
            Coding::One(way) => { let to = of(way); self.jump(to) }
            Coding::Tag { .. } => {
                let v = if cases.iter().any(|c| c.2 != cases[0].2) { self.load_tag(p, shape) } else { NO_VALUE };
                self.branch_on(v, shape.tag, cases);
            }
            Coding::Niche { start, first, count, data, gone } => {
                let (other, start) = (of(data), start as i128);
                let mut list = vec![(0, start - 1, other)];
                for i in 0..count {
                    // The number of `data` itself is never there, so it may lead anywhere.
                    if first + i == data { if let Some(c) = list.last_mut() { c.1 += 1 } continue }
                    list.push((start + i as i128, start + i as i128, of(first + i)));
                }
                if gone.is_some() { list.push((start + count as i128, start + count as i128, cases[cases.len() - 1].2)) }
                let end = start + count as i128 + gone.is_some() as i128;
                if end <= highest(shape.tag) as i128 { list.push((end, i128::MAX, other)) }
                if list.iter().all(|c| c.2 == other) { return self.jump(other) }
                let v = self.load_tag(p, shape);
                self.branch_on(v, shape.tag, list);
            }
        }
    }
    /// The place of the variant in the list, and the type of that number.
    pub(super) fn way_at(&mut self, p: Place, shape: &Shape) -> (Value, Ty) {
        match shape.coding {
            Coding::One(way) => (self.constant(Ty::U32, way as u64), Ty::U32),
            Coding::Tag { .. } => (self.load_tag(p, shape), shape.tag),
            Coding::Niche { start, first, count: 1, data, .. } if first + data == 1 => {
                let (a, b) = (self.load_tag(p, shape), self.constant(shape.tag, start));
                let v = self.emit(Inst::Cmp { op: if data == 1 { CmpOp::Ne } else { CmpOp::Eq }, ty: shape.tag, a, b });
                (self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U8, a: v }), Ty::U8)
            }
            Coding::Niche { start, first, count, data, .. } => {
                // `data`, but the other one where the number is one of those.
                let ty = Ty::U64;
                let (a, b) = (self.load_tag(p, shape), self.constant(shape.tag, start));
                let a = self.plain(BinOp::Sub, shape.tag, a, b);
                let b = self.constant(shape.tag, count as u64);
                let is = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: shape.tag, a, b });
                let (a, is) = (if shape.tag == ty { a } else { self.emit(Inst::Cast { from: shape.tag, to: ty, a }) }, self.emit(Inst::Cast { from: Ty::Bool, to: ty, a: is }));
                let (zero, b, d) = (self.constant(ty, 0), self.constant(ty, first as u64), self.constant(ty, data as u64));
                let all = self.plain(BinOp::Sub, ty, zero, is);
                let a = self.plain(BinOp::Add, ty, a, b);
                let a = self.plain(BinOp::Xor, ty, a, d);
                let a = self.plain(BinOp::And, ty, a, all);
                (self.plain(BinOp::Xor, ty, a, d), ty)
            }
        }
    }
    /// Are the values at these places the same variant?
    pub(super) fn same_way(&mut self, a: Place, b: Place, shape: &Shape) -> Value {
        if let Coding::Niche { start, count, .. } = shape.coding && !(count == 1 && shape.ways.len() == 2) {
            // The same number, or both have none of these.
            let (x, y) = (self.load_tag(a, shape), self.load_tag(b, shape));
            let same = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: shape.tag, a: x, b: y });
            let [x, y] = [x, y].map(|v| self.is_between(shape.tag, v, start as i128, start as i128 + count as i128 - 1));
            let any = self.plain(BinOp::Or, Ty::Bool, x, y);
            let none = self.emit(Inst::Not { ty: Ty::Bool, a: any });
            return self.plain(BinOp::Or, Ty::Bool, same, none);
        }
        let ((a, ty), (b, _)) = (self.way_at(a, shape), self.way_at(b, shape));
        self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b })
    }
    /// Make what is at `p` that variant, whose fields are written next. Only values with many
    /// scalars are always copied as a whole, so the others get those that it does not have too.
    pub(super) fn set_way(&mut self, p: Place, t: Tv, way: u32) {
        let shape = self.shape(t);
        self.put_way(p, &shape, way);
        self.set_mark(p, &shape);
        if matches!(p, Place::Locals(_) | Place::Zero) || !shape.varies() || shape.layout.scalars > BY_SCALARS { return }
        let own = [shape.tag_at.0];
        let mut list = vec![];
        let (first, count) = shape.ways[way as usize];
        for part in &shape.parts[first as usize..][..count as usize] { self.tt.scalars(&self.c.vars, part.ty, part.off, &mut list) }
        for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() {
            if own.contains(&off) || list.iter().any(|s| s.1 == off && s.0.size() >= ty.size()) { continue }
            let zero = self.constant(ty, 0);
            self.store(Self::part(p, off, i as u32), ty, zero);
        }
    }
    /// All scalars of the locals `from` have just been written to `to`, in order. Where those of a variant were covered
    /// by those of a later one, write them again if it is that variant (and `cond` holds). This stays in its block.
    pub(super) fn uncover(&mut self, from: Place, to: Place, t: Tv, cond: Option<Value>) {
        let t = self.c.vars.settle(t);
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) {
            let (len, elem, e) = (d.len, d.elem, self.layout(d.elem));
            for i in 0..len as u64 { self.uncover(Self::element(from, e, i), Self::element(to, e, i), elem, cond) }
            return;
        }
        let shape = self.shape(t);
        let ends: Vec<u64> = shape.parts.iter().map(|p| p.off as u64 + self.layout(p.ty).size).collect();
        let full = |w: &(u32, u32)| (w.0..w.0 + w.1).any(|i| self.layout(shape.parts[i as usize].ty).scalars > 0);
        // The number of a niche lies in a part. If a part writes its own there, that is wrong for another variant.
        let niche = matches!(shape.coding, Coding::Niche { .. });
        let several = shape.ways.iter().filter(|w| full(w)).count() > 1 || niche && cond.is_some();
        let mut again = false;
        for (w, &(first, count)) in shape.ways.iter().enumerate() {
            let mut is = None;
            for i in first..first + count {
                let part = shape.parts[i as usize];
                if self.layout(part.ty).scalars == 0 { continue }
                let covered = shape.parts.iter().enumerate().any(|(k, p)| !(first..first + count).contains(&(k as u32)) &&
                    p.scalar > part.scalar && self.layout(p.ty).scalars > 0 && (p.off as u64) < ends[i as usize] && (part.off as u64) < ends[k]);
                let mixed = self.is_mixed(part.ty);
                if !covered && !mixed { continue }
                let cond = if !several { cond } else {
                    if is.is_none() {
                        let v = self.is_way(from, &shape, w as u32);
                        is = Some(match cond { Some(c) => self.plain(BinOp::And, Ty::Bool, c, v), None => v });
                    }
                    is
                };
                let (a, b) = (Self::part(from, part.off, part.scalar), Self::part(to, part.off, part.scalar));
                if let (true, Some(c)) = (covered, cond) {
                    for (i, (ty, off)) in self.scalars(part.ty).into_iter().enumerate() { self.store_if(c, Self::part(a, off, i as u32), Self::part(b, off, 0), ty) }
                }
                if mixed { self.uncover(a, b, part.ty, cond); again |= cond.is_none() }
            }
        }
        // Nothing else lies there, so the number is right in any case.
        if again && niche { let v = self.load_tag(from, &shape); self.store(Self::part(to, shape.tag_at.0, shape.tag_at.1), shape.tag, v) }
    }
    /// Copy a scalar from a local to memory if `cond` holds.
    fn store_if(&mut self, cond: Value, from: Place, to: Place, ty: Ty) {
        let bits = match ty.size() { _ if ty == Ty::Usize => ty, 1 => Ty::U8, 2 => Ty::U16, 4 => Ty::U32, _ => Ty::U64 };
        let mut v = self.load(from, ty);
        if ty.is_float() {
            self.slots.push(Slot { size: ty.size(), align: ty.size() });
            let at = Place::Slot(SlotId(self.slots.len() as u32 - 1), 0);
            self.store(at, ty, v);
            v = self.load(at, bits);
        } else if ty != bits { v = self.emit(Inst::Cast { from: ty, to: bits, a: v }) }
        let old = self.load(to, bits);
        let (zero, one) = (self.constant(bits, 0), self.emit(Inst::Cast { from: Ty::Bool, to: bits, a: cond }));
        let all = self.plain(BinOp::Sub, bits, zero, one);
        let v = self.plain(BinOp::Xor, bits, v, old);
        let v = self.plain(BinOp::And, bits, v, all);
        let v = self.plain(BinOp::Xor, bits, v, old);
        self.store(to, bits, v);
    }
    /// The number that says that nothing is there, and the variant for that, if it is one: it owns nothing, or what it has is to
    /// say so too.
    pub(super) fn gone_way(&self, shape: &Shape) -> (u64, Option<u32>) {
        let free = |w: &(u32, u32)| !(w.0..w.0 + w.1).any(|i| self.tt.owns(&self.c.vars, shape.parts[i as usize].ty));
        let way = match shape.coding { Coding::One(way) => Some(way), _ => shape.ways.iter().position(free).map(|w| w as u32) };
        if let (Coding::Tag { gone: Some(n) } | Coding::Niche { gone: Some(n), .. }, None) = (shape.coding, way) { return (n, None) }
        // Otherwise one that has nothing in it.
        let way = way.unwrap_or(match shape.coding { Coding::Niche { data, .. } => data, _ => 0 });
        (shape.number(way).unwrap_or(0), Some(way))
    }
    /// The enum at `p`, or the like, has been moved away. Let it be a variant that owns nothing, or none at all.
    pub(super) fn forget_way(&mut self, p: Place, t: Tv, shape: &Shape) {
        let (number, way) = self.gone_way(shape);
        if shape.tag != Ty::Unit { self.store_tag(p, shape, number) }
        for i in way.and_then(|w| shape.ways.get(w as usize)).map_or(0..0, |w| w.0..w.0 + w.1) {
            let (p, t) = self.field(p, t, i);
            self.forget_parts(p, t);
        }
    }
}
