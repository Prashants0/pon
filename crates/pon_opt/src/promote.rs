//! Slots become SSA values.
//!
//! A slot is looked at as cells: an offset and a type that loads and stores
//! use. A cell becomes a variable if every access to its bytes is known: the
//! slot is private, nothing else overlaps the cell, and no value comes into it
//! from memory that stays memory. (Loading that value would be a new read, of
//! bytes that may be undefined.) The other direction is fine: a copy out of
//! promoted cells becomes stores.
//!
//! Variants of an enum may have different numbers at the same bytes, and a bool may be the byte that also says which
//! variant it is. Then the bytes are one cell with a number without a sign (`Words`), of which loads take a part and
//! where stores put one. `walk` finds out where a bool still is nothing but that. If there is an address or a length
//! among them, the cell is a Usize, and the function is told that the others are no longer apart from those
//! (`Func::mixes`). Of a decimal, the number with its bits takes part (`Op::Bits`).
//!
//! Copies between slots carry cells from one to the other, so the two sides
//! get the same cells first. Then what cannot be promoted is found, passed on
//! along the copies, and the variables that are left are put into SSA form as
//! `build` does it.
use crate::build::Begin;
use crate::cfg::*;
use crate::mem::*;
use pon_ir::{BinOp, CmpOp, Ty};
use pon_ssa::{Func, Loc, Node, Op, Value};

/// Cells of one slot, and in all. Slots with more stay in memory.
const MAX_CELLS: usize = 64;
const MAX_ALL: usize = 1 << 14;
/// Blocks times variables, which bounds the work.
const MAX_WORK: usize = 1 << 24;
/// Values with a decimal and a number at one place that are in registers at once.
const MAX_BITS: usize = 16;

struct Cell { slot: u32, off: u32, ty: Ty, good: bool, var: u32 }
impl Cell { fn end(&self) -> u32 { self.off + self.ty.size() } }

/// For what cannot panic.
const NOWHERE: Loc = Loc { func: pon_ir::SymId(0), pos: pon_ir::Pos { line: 0, col: 0 } };

/// A copy; the sides are places in slots, if they are known exactly.
struct Move { to: Option<(u32, u32)>, from: Option<(u32, u32)>, size: u32 }

struct Cells {
    list: Vec<Cell>,
    at: Map<u32>,
    /// Per slot its cells, and the copies it takes part in.
    of: Vec<Vec<u32>>,
    copies: Vec<Vec<u32>>,
    /// Slots that stay in memory as a whole.
    lost: Vec<bool>,
    /// Parts of slots that do.
    holes: Vec<(u32, u32, u32)>,
    size: Vec<u32>,
    /// The cells of slots that are used in different ways, once it is known that there are some.
    words: Option<Words>,
    /// Uses that do not agree with a cell.
    odd: Vec<(u32, u32, Ty)>,
}

/// A cell that covers all uses of its bytes. `apart`: they cannot be of one number, or are left in memory. `bits`: some are of a decimal, some not.
#[derive(Clone, Copy)]
struct Word { off: u32, ty: Ty, apart: bool, bits: bool }
impl Word { fn has(&self, off: u32, ty: Ty) -> bool { self.off <= off && off + ty.size() <= self.off + self.ty.size() } }
/// The type of a cell for two uses, of which the larger one has this size.
fn number(size: u32, a: Ty, b: Ty) -> Ty { match size { 1 => Ty::U8, 2 => Ty::U16, 4 => Ty::U32, _ if a == Ty::Usize || b == Ty::Usize => Ty::Usize, _ => Ty::U64 } }
/// Those of each slot, and whether other types are in one of a Usize, as in `Func::mixes`.
struct Words(Vec<Vec<Word>>, bool);
impl Words {
    fn find(&self, slot: u32, off: u32, ty: Ty) -> Option<(u32, Ty)> { self.0[slot as usize].iter().find(|w| w.has(off, ty)).filter(|w| !w.apart).map(|w| (w.off, w.ty)) }
    /// Make room for a use. Returns the cell if it is new or another one than before.
    fn add(&mut self, slot: u32, off: u32, ty: Ty) -> Option<(u32, Ty)> {
        let list = &mut self.0[slot as usize];
        if let Some(w) = list.iter_mut().find(|w| w.has(off, ty)) {
            if w.ty == ty { return None }
            w.apart |= !is_part((off, ty), (w.off, w.ty));
            if w.apart { return None }
            let all = number(w.ty.size(), w.ty, ty);
            w.bits |= w.ty.is_float() || ty.is_float();
            self.1 |= all == Ty::Usize;
            if w.ty == all { return None }
            w.ty = all;
            return Some((w.off, all));
        }
        // Types are aligned to their size, so what overlaps with this one is inside.
        let mut new = Word { off, ty, apart: false, bits: false };
        list.retain(|w| {
            if w.off + w.ty.size() <= off || off + ty.size() <= w.off { return true }
            new.apart |= w.apart || !is_part((w.off, w.ty), (off, ty));
            new.ty = number(ty.size(), ty, w.ty);
            new.bits |= w.bits || w.ty.is_float() || ty.is_float();
            self.1 |= new.ty == Ty::Usize;
            false
        });
        list.push(new);
        Some((off, new.ty))
    }
    /// From all uses, and with the same cells on both sides of each copy.
    fn new(c: &Cells, moves: &[Move]) -> Words {
        let mut words = Words(vec![vec![]; c.of.len()], false);
        let mut work: Vec<(u32, u32, Ty)> = c.list.iter().map(|c| (c.slot, c.off, c.ty)).chain(c.odd.iter().copied()).collect();
        while let Some((slot, off, ty)) = work.pop() {
            let Some((off, ty)) = words.add(slot, off, ty) else { continue };
            if words.0[slot as usize].len() > MAX_CELLS { continue }
            for &m in &c.copies[slot as usize] {
                let m = &moves[m as usize];
                for (this, other) in [(m.to, m.from), (m.from, m.to)] {
                    let (Some((s, o)), Some((t, q))) = (this, other) else { continue };
                    if s == slot && off >= o && off + ty.size() <= o + m.size && (off - o + q) % ty.size() == 0 { work.push((t, off - o + q, ty)) }
                }
            }
        }
        words
    }
    /// Values with a decimal and a number at one place want both kinds of registers. If more than `MAX_BITS` are needed at once, from
    /// their first to their last use, all of those stay in memory: each would be written there and read again anyway. All, so that
    /// the next time the answer is the same.
    fn limit(&mut self, f: &Func, slots: &Slots) {
        let bits = |list: &[Word]| list.iter().any(|w| w.bits && !w.apart);
        if self.0.iter().filter(|w| bits(w)).count() <= MAX_BITS { return }
        let mut span = vec![(NONE, 0); self.0.len()];
        let mut starts = vec![];
        for (now, &v) in f.blocks.iter().flat_map(|b| &b.nodes).enumerate() {
            let sides = match f.node(v).op { Op::Load { addr, .. } | Op::Store { addr, .. } => [Some(addr), None], Op::Copy { to, from, .. } => [Some(to), Some(from)], _ => continue };
            for s in sides.into_iter().flatten().map(|a| slots.of[a.0 as usize]).filter(|&s| s != NONE && bits(&self.0[s as usize])) {
                if span[s as usize].0 == NONE { span[s as usize].0 = now as u32; starts.push(s) }
                span[s as usize].1 = now as u32;
            }
        }
        let mut open: Vec<u32> = vec![];
        for s in starts {
            open.retain(|&o| span[o as usize].1 >= span[s as usize].0);
            open.push(s);
            if open.len() > MAX_BITS { for &o in &open { for w in &mut self.0[o as usize] { w.apart |= w.bits } } }
        }
    }
}
/// The number that a decimal is by its bits.
fn bits(ty: Ty) -> Ty { if ty == Ty::F32 { Ty::U32 } else { Ty::U64 } }
/// May two uses that overlap be of one number? Bytes that are put together to one are left to `bytes`.
fn is_part(a: (u32, Ty), b: (u32, Ty)) -> bool {
    let (part, all) = if a.1.size() < b.1.size() { (a, b) } else { (b, a) };
    part.0 == all.0 || part.1.size() * 2 == all.1.size()
}
impl Cells {
    /// The cell at a place, made if needed.
    fn add(&mut self, slot: u32, off: u32, ty: Ty) -> Option<u32> {
        if self.lost[slot as usize] { return None }
        let (off, ty) = self.words.as_ref().and_then(|w| w.find(slot, off, ty)).unwrap_or((off, ty));
        let key = (slot as u64) << 32 | off as u64;
        if let Some(&c) = self.at.get(&key) {
            let old = self.list[c as usize].ty;
            if old == ty { return Some(c) }
            self.odd.push((slot, off, ty));
            self.holes.push((slot, off, off + old.size().max(ty.size())));
            return None;
        }
        if self.of[slot as usize].len() >= MAX_CELLS || self.list.len() >= MAX_ALL { self.lost[slot as usize] = true; return None }
        let c = self.list.len() as u32;
        self.list.push(Cell { slot, off, ty, good: true, var: NONE });
        self.at.insert(key, c);
        self.of[slot as usize].push(c);
        Some(c)
    }
    fn inside(&self, s: u32, lo: i64, hi: i64) -> bool { lo >= 0 && hi <= self.size[s as usize] as i64 }
    /// Part of a slot is used in a way that cells cannot follow.
    fn hole(&mut self, s: u32, span: Option<(i64, i64)>) {
        match span {
            Some((lo, hi)) if self.inside(s, lo, hi) => self.holes.push((s, lo as u32, hi as u32)),
            _ => self.lost[s as usize] = true,
        }
    }
    /// Good cells within part of a slot.
    fn within(&self, (s, off): (u32, u32), size: u32) -> impl Iterator<Item = &Cell> {
        let cells = &self.of[s as usize];
        let first = cells.partition_point(|&c| self.list[c as usize].off < off);
        cells[first..].iter().map(|&c| &self.list[c as usize]).take_while(move |c| c.end() <= off + size).filter(|c| c.good)
    }
    /// Are there slots that cells of whole numbers would help?
    fn is_worth_it(&self) -> bool {
        let fine = |s: u32| !self.lost[s as usize];
        self.odd.iter().any(|&(s, off, ty)| fine(s) && self.of[s as usize].iter().any(|&c| { let c = &self.list[c as usize]; c.off == off && is_part((off, ty), (off, c.ty)) }))
            || self.of.iter().enumerate().any(|(s, of)| fine(s as u32) && of.len() > 1 && self.overlaps(of))
    }
    fn overlaps(&self, of: &[u32]) -> bool {
        // Few slots have parts of different sizes.
        let size = |c: u32| self.list[c as usize].ty.size();
        of.iter().any(|&c| size(c) != size(of[0])) && of.iter().any(|&a| of.iter().any(|&b| {
            let (a, b) = (&self.list[a as usize], &self.list[b as usize]);
            a.off < b.off && b.off < a.end() && is_part((a.off, a.ty), (b.off, b.ty))
        }))
    }
    fn find(&self, slot: u32, off: u32, ty: Ty) -> Option<&Cell> {
        self.at.get(&((slot as u64) << 32 | off as u64)).map(|&c| &self.list[c as usize]).filter(|c| c.ty == ty)
    }
}

/// Returns whether anything changed.
pub fn promote(f: &mut Func, begins: &[Begin]) -> bool { promote_as(f, None, begins).unwrap_or_else(|w| promote_as(f, Some(w), begins).unwrap_or(false)) }
/// The cells are given if that is worth another try.
fn promote_as(f: &mut Func, words: Option<Words>, begins: &[Begin]) -> Result<bool, Words> {
    if f.slots.is_empty() || !f.blocks.iter().any(|b| b.nodes.iter().any(|&v| matches!(f.node(v).op, Op::SlotAddr(_)))) { return Ok(false) }
    let slots = Slots::new(f);
    let count = f.slots.len();
    let mut c = Cells {
        list: vec![], at: Map::default(), of: vec![vec![]; count], copies: vec![vec![]; count],
        lost: slots.private.iter().map(|p| !p).collect(), holes: vec![], size: f.slots.iter().map(|s| s.size).collect(), words, odd: vec![],
    };
    let mut moves: Vec<Move> = vec![];
    // Loads and stores of cells, in order.
    let mut uses: Vec<(Value, u32, u32)> = vec![];
    for bl in &f.blocks {
        let mut checked = Checked::default();
        for &v in &bl.nodes {
            let op = f.node(v).op;
            let at = |addr: Value, off: i64, size: u32| (slots.of[addr.0 as usize] != NONE).then(|| place(f, &slots, addr, off, size as u64, |v| checked.range(f, v)));
            let exact = |c: &Cells, p: &Place| match (p.base, p.index) {
                (Base::Slot(s), Index::No) if c.inside(s, p.off, p.off.saturating_add(p.size as i64)) => Some((s, p.off as u32)),
                _ => None,
            };
            let slot = |p: &Place| if let Base::Slot(s) = p.base { s } else { unreachable!("a place in a slot") };
            match op {
                Op::Bounds { .. } => checked.pass(f, &op),
                Op::Load { addr, off } | Op::Store { addr, off, .. } => {
                    let ty = if let Op::Store { a, .. } = op { f.ty(a) } else { f.ty(v) };
                    let Some(p) = at(addr, off as i64, ty.size()) else { continue };
                    match exact(&c, &p) {
                        Some((s, off)) => if let Some(cell) = c.add(s, off, ty) { uses.push((v, cell, off - c.list[cell as usize].off)) },
                        None => c.hole(slot(&p), p.span),
                    }
                }
                Op::Copy { to, from, size, .. } => {
                    let mut sides = [None; 2];
                    for (side, addr) in sides.iter_mut().zip([to, from]) {
                        let Some(p) = at(addr, 0, size) else { continue };
                        *side = exact(&c, &p);
                        if side.is_none() { c.hole(slot(&p), p.span) }
                    }
                    let k = moves.len() as u32;
                    for (s, _) in sides.iter().flatten() { c.copies[*s as usize].push(k) }
                    moves.push(Move { to: sides[0], from: sides[1], size });
                }
                Op::PrintBytes { addr, .. } => { let s = slots.of[addr.0 as usize]; if s != NONE { c.lost[s as usize] = true } }
                _ => {}
            }
        }
    }
    if c.lost.iter().all(|&l| l) { return Ok(false) }
    if c.words.is_none() && c.is_worth_it() {
        let mut words = Words::new(&c, &moves);
        words.limit(f, &slots);
        return Err(words)
    }

    // Both sides of a copy have the same cells.
    let mut next = 0;
    while next < c.list.len() {
        let Cell { slot, off, ty, .. } = c.list[next];
        next += 1;
        let end = off + ty.size();
        for i in 0..c.copies[slot as usize].len() {
            let m = &moves[c.copies[slot as usize][i] as usize];
            let (size, sides) = (m.size, [(m.to, m.from), (m.from, m.to)]);
            for (this, other) in sides {
                let Some((s, o)) = this else { continue };
                if s != slot || end <= o || off >= o + size { continue }
                if off < o || end > o + size { c.holes.push((slot, off, end)); continue }
                let Some((t, q)) = other else { continue };
                // Where it is not aligned no load can have used it.
                if (off - o + q) % ty.size() != 0 { c.holes.push((slot, off, end)); continue }
                c.add(t, off - o + q, ty);
            }
        }
    }

    // What stays in memory.
    for of in &mut c.of { of.sort_unstable_by_key(|&i| c.list[i as usize].off) }
    for m in &moves {
        if let Some((t, q)) = m.to && m.from.is_none_or(|(s, _)| c.lost[s as usize]) { c.holes.push((t, q, q + m.size)) }
    }
    let mut full = vec![true; count];
    let mut bad: Vec<u32> = vec![];
    let mark = |c: &mut Cells, i: u32, bad: &mut Vec<u32>| if std::mem::replace(&mut c.list[i as usize].good, false) { bad.push(i) };
    for s in 0..count {
        full[s] = !c.lost[s];
        let of = std::mem::take(&mut c.of[s]);
        for (k, &i) in of.iter().enumerate() {
            if c.lost[s] { mark(&mut c, i, &mut bad); continue }
            // Cells have at most 8 bytes.
            for &j in of[..k].iter().rev().take(8) {
                if c.list[j as usize].end() > c.list[i as usize].off { mark(&mut c, i, &mut bad); mark(&mut c, j, &mut bad) }
            }
        }
        c.of[s] = of;
    }
    for (s, lo, hi) in std::mem::take(&mut c.holes) {
        full[s as usize] = false;
        for k in 0..c.of[s as usize].len() {
            let i = c.of[s as usize][k];
            let cell = &c.list[i as usize];
            if cell.off < hi && lo < cell.end() { mark(&mut c, i, &mut bad) }
        }
    }
    for m in &moves {
        let (Some((t, q)), Some((s, o))) = (m.to, m.from) else { continue };
        for k in 0..c.of[t as usize].len() {
            let i = c.of[t as usize][k];
            let cell = &c.list[i as usize];
            if cell.off < q || cell.end() > q + m.size { continue }
            if c.find(s, cell.off - q + o, cell.ty).is_none() { mark(&mut c, i, &mut bad) }
        }
    }
    while let Some(i) = bad.pop() {
        let Cell { slot, off, ty, .. } = c.list[i as usize];
        full[slot as usize] = false;
        for k in 0..c.copies[slot as usize].len() {
            let m = &moves[c.copies[slot as usize][k] as usize];
            let (Some((t, q)), Some((s, o))) = (m.to, m.from) else { continue };
            if s != slot || off < o || off + ty.size() > o + m.size { continue }
            if let Some(&j) = c.at.get(&((t as u64) << 32 | (off - o + q) as u64)) { mark(&mut c, j, &mut bad) }
        }
    }
    let mut vars = 0;
    for cell in c.list.iter_mut().filter(|c| c.good) { cell.var = vars; vars += 1 }
    if vars == 0 || vars as usize * f.blocks.len() > MAX_WORK { return Ok(false) }

    // Of slots that are not `full`, some memory is still written.
    let mut work: Vec<u32> = (0..count as u32).filter(|&s| !full[s as usize]).collect();
    while let Some(s) = work.pop() {
        for &k in &c.copies[s as usize] {
            if let Move { to: Some((t, _)), from: Some((from, _)), .. } = moves[k as usize] && from == s && std::mem::replace(&mut full[t as usize], false) { work.push(t) }
        }
    }
    f.mixes |= c.words.as_ref().is_some_and(|w| w.1);
    rename(f, &c, &moves, &uses, &full, vars as usize, begins);
    Ok(true)
}

/// Variables being put into SSA form, given their values at the ends of the
/// blocks that set them.
pub struct Rename<'f> {
    pub f: &'f mut Func,
    preds: Preds,
    pub defs: Defs,
    types: Vec<Ty>,
    joins: Joins,
    /// Parameters of loop headers without arguments so far: (block, variable, value).
    open: Vec<(u32, u32, Value)>,
    undefined: Vec<Value>,
}

/// Replace the loads and stores of all good cells.
fn rename(f: &mut Func, c: &Cells, moves: &[Move], uses: &[(Value, u32, u32)], full: &[bool], vars: usize, begins: &[Begin]) {
    let mut types = vec![Ty::Unit; vars];
    for cell in c.list.iter().filter(|c| c.good) { types[cell.var as usize] = cell.ty }
    let preds = Preds::new(f);
    let mut rep = identity(f.nodes.len());
    let mut r = Rename::new(f, preds, types);
    let (mut uses, mut moves) = (uses.iter().peekable(), moves.iter());
    for b in 0..r.f.blocks.len() as u32 {
        let nodes = std::mem::take(&mut r.f.blocks[b as usize].nodes);
        let mut out = Vec::with_capacity(nodes.len());
        for v in nodes {
            let (cell, at) = uses.next_if(|u| u.0 == v).map(|u| (&c.list[u.1 as usize], u.2)).filter(|c| c.0.good).unzip();
            let at = 8 * at.unwrap_or(0);
            match (r.f.node(v).op, cell) {
                (Op::Load { .. }, Some(cell)) if r.f.ty(v) != cell.ty => {
                    let a = r.read(b, cell.var, 0);
                    rep[v.0 as usize] = r.take_part(&mut out, a, at, r.f.ty(v));
                }
                (Op::Load { .. }, Some(cell)) => rep[v.0 as usize] = r.read(b, cell.var, 0),
                (Op::Store { a, .. }, Some(cell)) if r.f.ty(a) != cell.ty => {
                    let old = if r.f.ty(a).size() < cell.ty.size() { Some(r.read(b, cell.var, 0)) } else { None };
                    let a = r.put_part(&mut out, a, at, cell.ty, old);
                    r.defs.set(b, cell.var, a);
                }
                (Op::Store { a, .. }, Some(cell)) => r.defs.set(b, cell.var, a),
                (Op::Copy { to: addr, .. }, _) => {
                    let Some(m) = moves.next() else { unreachable!("every copy was looked at") };
                    let Some((s, o)) = m.from else { out.push(v); continue };
                    let cells: Vec<(u32, u32, Ty)> = c.within((s, o), m.size).map(|c| (c.off - o, c.var, c.ty)).collect();
                    let cells: Vec<(u32, Ty, Value)> = cells.into_iter().map(|(off, var, ty)| (off, ty, r.read(b, var, 0))).collect();
                    // Bytes that are not in cells were never written if the slot is full.
                    if !full[s as usize] { out.push(v) }
                    for (off, ty, a) in cells {
                        match m.to.and_then(|(t, q)| c.find(t, q + off, ty)).filter(|c| c.good) {
                            Some(cell) => r.defs.set(b, cell.var, a),
                            None => {
                                r.f.nodes.push(Node { op: Op::Store { addr, off: off as i32, a }, ty: Ty::Unit });
                                out.push(Value(r.f.nodes.len() as u32 - 1));
                            }
                        }
                    }
                }
                (Op::SlotAddr(s), _) => {
                    out.push(v);
                    let Ok(k) = begins.binary_search_by_key(&v, |b| b.at) else { continue };
                    for cell in c.of[s.0 as usize].iter().map(|&i| &c.list[i as usize]).filter(|c| c.good) {
                        let old = begins[k].from.and_then(|from| c.find(from.0, cell.off, cell.ty)).filter(|c| c.good);
                        let a = if let Some(old) = old { r.read(b, old.var, 0) } else { r.nothing(cell.var) };
                        r.defs.set(b, cell.var, a);
                    }
                }
                _ => out.push(v),
            }
        }
        r.f.blocks[b as usize].nodes = out;
    }
    r.finish(rep);
}

impl<'f> Rename<'f> {
    pub fn new(f: &'f mut Func, preds: Preds, types: Vec<Ty>) -> Rename<'f> {
        Rename { defs: Defs::new(f.blocks.len(), types.len()), preds, types, joins: Joins::default(), open: vec![], undefined: vec![], f }
    }

    /// Enter the parameters that were needed, and make the given replacements.
    pub fn finish(mut self, mut rep: Vec<Value>) {
        while let Some((b, l, v)) = self.open.pop() {
            let list: Vec<(u32, Value)> = (0..self.preds.of(b as usize).len()).map(|i| { let e = self.preds.of(b as usize)[i]; (e, self.read(e / 2, l, 0)) }).collect();
            self.joins.add(v, b, &list);
        }
        let Rename { f, joins, undefined, .. } = self;
        rep.extend((rep.len() as u32..f.nodes.len() as u32).map(Value));
        joins.copies(&mut rep);
        joins.connect(&rep, &mut f.blocks);
        f.blocks[0].nodes.splice(0..0, undefined);
        rewrite(f, &rep);
    }

    fn add(&mut self, out: &mut Vec<Value>, op: Op, ty: Ty) -> Value { let v = self.node(op, ty); out.push(v); v }
    fn bin(&mut self, out: &mut Vec<Value>, op: BinOp, a: Value, bits: u64) -> Value {
        let ty = self.f.ty(a);
        let b = self.add(out, Op::Const(bits), if matches!(op, BinOp::Shl | BinOp::Shr) { Ty::U64 } else { ty });
        self.add(out, Op::Bin { op, a, b, trap: false, loc: NOWHERE }, ty)
    }
    /// The number of type `ty` that begins at a bit of `a`.
    fn take_part(&mut self, out: &mut Vec<Value>, a: Value, at: u32, ty: Ty) -> Value {
        let a = if at > 0 { self.bin(out, BinOp::Shr, a, at as u64) } else { a };
        if ty.is_float() {
            let a = if self.f.ty(a).size() == ty.size() { a } else { self.add(out, Op::Cast(a), bits(ty)) };
            return self.add(out, Op::Bits(a), ty);
        }
        if ty != Ty::Bool { return self.add(out, Op::Cast(a), ty) }
        let a = if self.f.ty(a) == Ty::U8 { a } else { self.add(out, Op::Cast(a), Ty::U8) };
        let zero = self.add(out, Op::Const(0), Ty::U8);
        self.add(out, Op::Cmp { op: CmpOp::Ne, a, b: zero }, Ty::Bool)
    }
    /// The number `old` of type `ty`, but with `a` from a bit on.
    fn put_part(&mut self, out: &mut Vec<Value>, a: Value, at: u32, ty: Ty, old: Option<Value>) -> Value {
        let size = self.f.ty(a).size();
        let a = if self.f.ty(a).is_float() { let plain = if size == ty.size() { ty } else { bits(self.f.ty(a)) }; self.add(out, Op::Bits(a), plain) } else { a };
        // What is above the number must be zero.
        let plain = match self.f.ty(a) { Ty::I8 => Some(Ty::U8), Ty::I16 => Some(Ty::U16), Ty::I32 => Some(Ty::U32), _ => None };
        let a = if let Some(plain) = plain && plain != ty { self.add(out, Op::Cast(a), plain) } else { a };
        let a = if self.f.ty(a) == ty { a } else { self.add(out, Op::Cast(a), ty) };
        let Some(old) = old else { return a };
        let a = if at > 0 { self.bin(out, BinOp::Shl, a, at as u64) } else { a };
        let rest = self.bin(out, BinOp::And, old, pon_ssa::interp::mask(ty, !(((1u64 << (8 * size)) - 1) << at)));
        self.add(out, Op::Bin { op: BinOp::Or, a: rest, b: a, trap: false, loc: NOWHERE }, ty)
    }
    /// What is undefined, and only copied.
    fn nothing(&mut self, l: u32) -> Value {
        let v = self.node(Op::Const(0), self.types[l as usize]);
        self.undefined.push(v);
        v
    }
    fn node(&mut self, op: Op, ty: Ty) -> Value { self.f.nodes.push(Node { op, ty }); Value(self.f.nodes.len() as u32 - 1) }

    /// Value of a variable at the end of a block as far as it has been done.
    pub fn read(&mut self, first: u32, l: u32, nest: u32) -> Value {
        let mut b = first;
        let mut path = vec![];
        let v = loop {
            let v = self.defs.get(b, l);
            if v.0 != NONE { break v }
            path.push(b);
            let preds = self.preds.of(b as usize);
            if preds.is_empty() {
                break self.nothing(l);
            }
            if preds.iter().any(|&e| e / 2 >= b) || nest > 200 && preds.len() > 1 {
                let v = self.node(Op::Param, self.types[l as usize]);
                self.defs.set(b, l, v);
                self.open.push((b, l, v));
                break v;
            }
            if let [e] = *preds { b = e / 2; continue }
            let edges = preds.to_vec();
            let list: Vec<(u32, Value)> = edges.into_iter().map(|e| (e, self.read(e / 2, l, nest + 1))).collect();
            if list.iter().all(|a| a.1 == list[0].1) { break list[0].1 }
            let v = self.node(Op::Param, self.types[l as usize]);
            self.joins.add(v, b, &list);
            break v;
        };
        for b in path { self.defs.set(b, l, v) }
        v
    }
}
