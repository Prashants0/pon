//! Memory of the program as the place of a value that finds no register: a number that was read from an array or struct on the
//! stack and that nothing overwrites while it is needed, or one that is written there soon. The first needs no load and no
//! store of its own, the second no store. Only for x86-64, where most operations can take an operand from memory.
use crate::NONE;
use crate::isel::{Con, Isel, K, Place, STORES};
use crate::ra::Range;
use crate::x64::{MemAt, XOp, out::ty_from_u32};

/// 8 bytes, or 16 if `wide`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Home { pub slot: u32, pub off: i64, pub wide: bool }
impl Home {
    fn end(&self) -> i64 { self.off + if self.wide { 16 } else { 8 } }
    pub fn overlaps(&self, o: &Home) -> bool { self.slot == o.slot && self.off < o.end() && o.off < self.end() }
}

/// What an instruction does to memory. `slot`: NONE for something that a pointer leads to.
#[derive(Clone, Copy, Debug)]
struct Touch { i: u32, slot: u32, from: i64, to: i64, writes: bool }

const ALL: (i64, i64) = (i64::MIN, i64::MAX);
/// Any slot, whether there are pointers to it or not.
const ANY: u32 = NONE - 1;
/// Steps for a function.
const BUDGET: u32 = 100_000;

#[derive(Default)]
pub struct Homes {
    /// In the order of the code
    touches: Vec<Touch>,
    /// The slots with a pointer to them
    exposed: Vec<bool>,
    /// The first store of each value to a slot
    stored: Vec<u32>,
    ready: bool,
    budget: u32,
    /// The places given away, with the ranges of points in which they have to keep their value, and the points from which they
    /// have another one earlier than the program says
    kept: Vec<(Home, u32, u32)>,
    early: Vec<(Home, u32)>,
}

fn touch(is: &Isel, i: u32, mut g: impl FnMut(u32, (i64, i64), bool)) {
    let m = &is.code[i as usize];
    let place = |p: Place, size: i64| (p.slot, (p.off, p.off + size));
    let at = |at: MemAt, size: u32| if at.slot == NONE || m.c != NONE { (at.slot, ALL) } else { (at.slot, (at.off as i64, at.off as i64 + size as i64)) };
    match m.k {
        K::Slot => { let (s, r) = place(is.places[m.n as usize], ty_from_u32(m.enc).size() as i64); g(s, r, m.fl & STORES != 0) }
        K::Copy => {
            let c = is.copies[m.n as usize];
            for (reg, p, writes) in [(m.b, c.from, false), (m.a, c.to, true)] {
                let (s, r) = if reg == NONE { place(p, c.size as i64) } else { (NONE, ALL) };
                g(s, r, writes)
            }
        }
        K::Call | K::Print => g(NONE, ALL, true),
        K::Packet => g(ANY, ALL, true),
        K::Op | K::Branch if m.enc != NONE => match is.x64_ops[m.enc as usize] {
            XOp::Load { .. } | XOp::LoadIdx { .. } => g(NONE, ALL, false),
            XOp::LoadSlotIdx { slot, .. } => g(slot, ALL, false),
            XOp::Store { .. } | XOp::StoreIdx { .. } | XOp::StoreImm { .. } | XOp::StoreIdxImm { .. } => g(NONE, ALL, true),
            XOp::StoreSlotIdx { slot, .. } => g(slot, ALL, true),
            XOp::StoreSlotImm { ty, slot, off, .. } => g(slot, (off as i64, off as i64 + ty.size() as i64), true),
            XOp::BinMem { ty, at: a, .. } | XOp::BranchCmpMem { ty, at: a, .. } | XOp::BranchCmpMemImm { ty, at: a, .. } => { let (s, r) = at(a, ty.size()); g(s, r, false) }
            XOp::FpBinMem { at: a, .. } | XOp::BranchFpCmpMem { at: a, .. } | XOp::JoinMem { at: a } => { let (s, r) = at(a, 8); g(s, r, false) }
            XOp::Packet(_) | XOp::Sums(_) => g(ANY, ALL, true),
            _ => {}
        },
        _ => {}
    }
}

/// Is this an access to 8 or 16 bytes of a slot?
fn direct(is: &Isel, i: u32, stores: bool) -> Option<Home> {
    let m = &is.code[i as usize];
    if m.k != K::Slot || (m.fl & STORES != 0) != stores { return None }
    let (p, size) = (is.places[m.n as usize], ty_from_u32(m.enc).size());
    (size == 8 || size == 16).then_some(Home { slot: p.slot, off: p.off, wide: size == 16 })
}

impl Homes {
    pub fn clear(&mut self) {
        self.ready = false;
        self.budget = BUDGET;
        self.kept.clear();
        self.early.clear();
    }

    fn prepare(&mut self, is: &Isel) {
        if std::mem::replace(&mut self.ready, true) { return }
        self.touches.clear();
        self.exposed.clear();
        self.exposed.resize(is.slot_used.len(), false);
        self.stored.clear();
        self.stored.resize(is.vregs.len(), NONE);
        for i in 0..is.code.len() as u32 {
            let m = &is.code[i as usize];
            touch(is, i, |slot, (from, to), writes| self.touches.push(Touch { i, slot, from, to, writes }));
            if m.c != NONE && self.stored.get(m.c as usize) == Some(&NONE) && direct(is, i, true).is_some() { self.stored[m.c as usize] = i }
            if m.k == K::Op && let Some(XOp::LeaSlotIdx { slot, .. }) = is.x64_ops.get(m.enc as usize) { self.exposed[*slot as usize] = true }
        }
        let mut seen = |c: Con| if let Con::Slot(s, _) = c { self.exposed[s as usize] = true };
        for v in &is.vregs { if v.is_const { seen(v.con) } }
        for a in &is.pool { if a.v == NONE { seen(a.c) } }
        for (_, a) in &is.edge_moves { if a.v == NONE { seen(a.c) } }
    }

    fn hits(&self, t: &Touch, h: &Home) -> bool {
        match t.slot { ANY => true, NONE => self.exposed[h.slot as usize], s => s == h.slot && t.from < h.end() && h.off < t.to }
    }

    /// Does nothing change `h` in `ranges`, those of a value that is in it from point `from` on?
    fn stays(&mut self, is: &Isel, h: &Home, from: u32, ranges: &[Range]) -> bool {
        for r in ranges {
            let first = self.touches.partition_point(|t| t.i * 2 + 1 < r.from.max(from));
            for t in &self.touches[first..] {
                if t.i * 2 >= r.to { break }
                if self.budget == 0 { return false }
                self.budget -= 1;
                // A store may be the last one to need the value.
                let read_first = is.code[t.i as usize].k == K::Slot && r.to <= t.i * 2 + 1;
                if t.writes && !read_first && self.hits(t, h) { return false }
            }
            if self.early.iter().any(|(o, at)| o.overlaps(h) && r.from.max(from) <= *at && *at < r.to) { return false }
        }
        self.budget = self.budget.saturating_sub((self.early.len() * ranges.len()) as u32);
        true
    }

    /// The home of `v`, which instruction `d` makes and which lives in these ranges.
    pub fn find(&mut self, is: &Isel, v: u32, d: u32, end: u32, ranges: &[Range]) -> Option<Home> {
        let read = direct(is, d, false);
        if read.is_none() && !matches!(is.code[d as usize].k, K::Op) { return None }
        self.prepare(is);
        let h = if let Some(h) = read {
            if h.wide != is.vregs[v as usize].wide || !self.stays(is, &h, d * 2 + 2, ranges) { return None }
            h
        } else {
            let s = self.stored[v as usize];
            if s == NONE || s <= d || s >= end { return None }
            let h = direct(is, s, true).filter(|h| h.wide == is.vregs[v as usize].wide)?;
            // It gets there already at `d`. Until the store nobody may look.
            let first = self.touches.partition_point(|t| t.i <= d);
            for t in &self.touches[first..] {
                if t.i >= s { break }
                if self.budget == 0 { return None }
                self.budget -= 1;
                if self.hits(t, &h) { return None }
            }
            if self.kept.iter().any(|(o, from, to)| o.overlaps(&h) && *from < s * 2 && d * 2 + 1 < *to) { return None }
            self.budget = self.budget.saturating_sub(self.kept.len() as u32);
            if !self.stays(is, &h, s * 2 + 2, ranges) { return None }
            self.early.push((h, d * 2 + 1));
            h
        };
        self.kept.extend(ranges.iter().map(|r| (h, r.from, r.to)));
        Some(h)
    }

    /// For the check: what instruction `i` changes.
    pub fn changed(is: &Isel, homes: &[Home], i: u32, mut g: impl FnMut(usize)) {
        let mut own = Homes { budget: 0, ..Default::default() };
        touch(is, i, |slot, (from, to), writes| if writes {
            if slot == NONE && !own.ready { own.prepare(is) }
            let t = Touch { i, slot, from, to, writes };
            for (n, h) in homes.iter().enumerate() { if own.hits(&t, h) { g(n) } }
        });
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::isel::{Copy, Mi, Span, Vreg};
    use tovi_ir::{BinOp, Ty};

    const F: Ty = Ty::F64;
    enum Do { Load(u32, i64, Ty), Store(u32, u32, i64, Ty), Op(u32, u32), Copy(u32, u32), Pointer, Index(u32), Call }
    use Do::*;

    /// Which of `values`, asked for in this order, get a home. Each `Load` and `Op` makes the next value.
    fn homes(code: &[Do], exposed: bool, values: &[u32]) -> Vec<bool> {
        let mut is = Isel::default();
        is.slot_used = vec![true; 2];
        let (mut made, mut last) = (vec![], vec![]);
        for (i, c) in code.iter().enumerate() {
            let none = Mi { a: NONE, b: NONE, c: NONE, d: NONE, ..Default::default() };
            let mut op = |x: XOp, m: Mi| { is.x64_ops.push(x); Mi { enc: is.x64_ops.len() as u32 - 1, ..m } };
            let mut place = |slot, off| { is.places.push(Place { slot, off }); is.places.len() as u32 - 1 };
            let d = made.len() as u32;
            let (m, wide) = match *c {
                Load(slot, off, ty) => (Mi { k: K::Slot, d, enc: ty as u32, n: place(slot, off), ..none }, ty.size() == 16),
                Store(v, slot, off, ty) => (Mi { k: K::Slot, fl: STORES, c: v, enc: ty as u32, n: place(slot, off), ..none }, false),
                Op(a, b) => (op(XOp::FpBin { op: BinOp::Add, single: false }, Mi { d, a, b, ..none }), false),
                Copy(to, from) => {
                    let p = |slot| Place { slot, off: 0 };
                    is.copies.push(self::Copy { to: p(to), from: p(from), size: 24 });
                    (Mi { k: K::Copy, n: is.copies.len() as u32 - 1, ..none }, false)
                }
                Pointer => (op(XOp::StoreImm { ty: F, off: 0, imm: 0 }, none), false),
                Index(slot) => (op(XOp::StoreSlotIdx { ty: F, slot, scale: 3, off: 0 }, none), false),
                Call => (Mi { k: K::Call, ..none }, false),
            };
            for v in [m.a, m.b, m.c] { if v != NONE { last[v as usize] = i as u32 * 2 + 1 } }
            if m.d != NONE { made.push(i as u32); last.push(i as u32 * 2 + 2); is.vregs.push(Vreg { con: Con::Num(0), is_const: false, float: true, wide }) }
            is.code.push(m);
        }
        is.spans.push(Span { start: 0, end: code.len() as u32 });
        if exposed { is.vregs.push(Vreg { con: Con::Slot(0, 0), is_const: true, float: false, wide: false }) }
        let mut h = Homes::default();
        h.clear();
        values.iter().map(|&v| {
            let d = made[v as usize];
            h.find(&is, v, d, code.len() as u32, &[Range { from: d * 2 + 1, to: last[v as usize], v }]).is_some()
        }).collect()
    }
    fn one(code: &[Do], exposed: bool, v: u32) -> bool { homes(code, exposed, &[v])[0] }

    #[test]
    fn what_was_read_stays_until_it_is_overwritten() {
        let wide = Ty::F64x2;
        assert!(one(&[Load(0, 0, F), Op(0, 0), Op(0, 1)], false, 0));
        for (between, exposed, good) in [
            (Store(1, 0, 0, F), false, false), (Store(1, 0, 8, F), false, true), (Store(1, 1, 0, F), false, true),
            (Pointer, false, true), (Pointer, true, false), (Call, false, true), (Call, true, false),
            (Index(0), false, false), (Index(1), false, true), (Copy(0, 1), false, false), (Copy(1, 0), false, true),
        ] {
            assert_eq!(one(&[Load(0, 0, F), Op(0, 0), between, Op(0, 1)], exposed, 0), good);
        }
        // Of 16 bytes both halves count, and an odd end of a neighbour.
        for (off, good) in [(-16, true), (-8, false), (0, false), (8, false), (16, true)] {
            assert_eq!(one(&[Load(0, 0, wide), Op(0, 0), Store(1, 0, off, if off < 0 { wide } else { F }), Op(0, 1)], false, 0), good, "{off}");
        }
        // The write itself may need it last.
        assert!(one(&[Load(0, 0, F), Store(0, 0, 0, F)], false, 0));
        assert!(!one(&[Load(0, 0, F), Op(0, 0), Store(1, 0, 0, F), Store(0, 1, 0, F)], false, 0));
        // An index may lead anywhere in the slot.
        assert!(!one(&[Load(0, 24, F), Op(0, 0), Index(0), Op(0, 1)], false, 0));
        // Four bytes are not enough.
        assert!(!one(&[Load(0, 0, Ty::F32), Op(0, 0)], false, 0));
    }

    #[test]
    fn what_is_written_soon_is_there_at_once() {
        let code = |between, after| [Load(1, 0, F), Op(0, 0), between, Store(1, 0, 0, F), after, Op(1, 0)];
        for (between, after, exposed, good) in [
            (Load(1, 8, F), Load(1, 8, F), false, true), (Load(0, 8, F), Load(0, 0, F), false, true),
            // The old value is still read, or something else gets there.
            (Load(0, 0, F), Load(1, 8, F), false, false), (Copy(1, 0), Load(1, 8, F), false, false), (Store(0, 0, 0, F), Load(1, 8, F), false, false),
            (Call, Load(1, 8, F), true, false), (Call, Load(1, 8, F), false, true),
            (Load(1, 8, F), Store(0, 0, 0, F), false, false), (Load(1, 8, F), Store(0, 0, 8, F), false, true),
            (Load(1, 8, F), Pointer, true, false), (Load(1, 8, F), Index(0), false, false), (Load(1, 8, F), Copy(0, 1), false, false),
        ] {
            assert_eq!(one(&code(between, after), exposed, 1), good);
        }
    }

    /// An old value that is needed after the new one is made, and before it is written: only one of them can be there.
    #[test]
    fn two_values_do_not_share_a_place() {
        let code = [Load(0, 0, F), Op(0, 0), Op(0, 1), Store(1, 0, 0, F), Op(1, 2)];
        assert_eq!(homes(&code, false, &[0, 1]), [true, false]);
        assert_eq!(homes(&code, false, &[1, 0]), [true, false]);
        // Without that need, both can.
        let code = [Load(0, 0, F), Op(0, 0), Op(1, 1), Store(1, 0, 0, F), Op(1, 2)];
        assert_eq!(homes(&code, false, &[0, 1]), [true, true]);
        assert_eq!(homes(&code, false, &[1, 0]), [true, true]);
    }
}
