//! How values lie in memory: as compact as in rustc, whose algorithm this follows.
//!
//! A *niche* is a run of numbers that a scalar in a type never is: a bool is no 2, a char no 0x110000, no length is
//! beyond `isize::MAX`. An enum uses one to say which variant it is, if all others have room beside it in the largest.
//! What a value that was moved away looks like (`own::forget`) is never one of these numbers, so `Some` of something that is gone is
//! still `Some`. Zero is in no niche.
use crate::types::*;
use crate::{instance, instance::is_std};
use pon_ir::Ty;
use std::cmp::Reverse;
use std::rc::Rc;

/// The numbers from `low` on that the scalar at `off` never is, `count` of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Niche { pub off: u32, pub scalar: u32, pub ty: Ty, pub low: u64, pub count: u64 }
impl Niche {
    /// Take `n` of them: the first one taken, and what is left. Those of words come from the top, where
    /// they are small negative numbers that fit into an instruction.
    fn take(self, n: u64) -> Option<(u64, Niche)> {
        if n > self.count { return None }
        let count = self.count - n;
        Some(if self.ty.size() == 8 { (self.low + count, Niche { count, ..self }) } else { (self.low, Niche { low: self.low + n, count, ..self }) })
    }
    fn at(self, off: u64) -> Niche { Niche { off: self.off + off as u32, ..self } }
}
/// The highest numbers are left alone: the length of a list of `()` may be `usize::MAX`.
const HIGHEST: u64 = u64::MAX - 63;
/// How many niches an address has. In rustc it is one; with fewer than a bool has, it is preferred in the same cases.
const ADDRESSES: u64 = 64;
const ADDRESS: Niche = Niche { off: 0, scalar: 0, ty: Ty::Usize, low: HIGHEST - ADDRESSES, count: ADDRESSES };

/// How a value says which variant it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coding {
    /// It is always this one. Of anything but an enum, 0.
    One(u32),
    /// By its place in the list. `gone`: the number of what was moved away, if no variant owns nothing.
    Tag { gone: Option<u64> },
    /// The variants from `first` on, `count` of them, are the numbers from `start` on. With any other it is
    /// `data`, which may be one of these too, and whose number then is never used.
    Niche { start: u64, first: u32, count: u32, data: u32 },
}

/// How a struct, enum, tuple, `Option` or `Result` lies in memory.
///
/// Every part has its place in bytes and its place among the scalars, which is that of its locals. Two parts of different
/// variants may lie at the same bytes. They have the same scalars only if they begin at the same byte and are made of the
/// same ones. Otherwise each has its own locals, and only in memory they lie over each other: see `Lower::uncover`.
#[derive(Debug, Clone)]
pub struct Shape {
    pub layout: Layout,
    /// The type of what says which variant it is, or Unit if there is only one.
    pub tag: Ty,
    /// Where that is, in bytes and in scalars.
    pub tag_at: (u32, u32),
    pub coding: Coding,
    /// For each variant, the first of its parts and how many there are.
    pub ways: Vec<(u32, u32)>,
    pub parts: Vec<Part>,
    /// Where the word is, in bytes and in scalars, that is 1 as long as the value is there. Only what
    /// has an `impl Drop` in the program has one, because no other part of it need say so.
    pub mark: Option<(u32, u32)>,
    pub niche: Option<Niche>,
    /// Different scalars lie at the same bytes somewhere in it. In memory it is copied by its bytes.
    pub mixed: bool,
    /// The types that lie where another variant has an address or a length, as `IrFn::mixes`.
    pub odd: u32,
    /// Nothing that it is made of is still open, so this stays the shape of the type.
    done: bool,
    /// The shapes of its parts that are not kept with their types, or nothing if all are.
    inner: Vec<Option<Rc<Shape>>>,
    /// There is no value of this type.
    pub never: bool,
}
impl Shape {
    pub fn empty(layout: Layout) -> Shape {
        Shape { layout, tag: Ty::Unit, tag_at: (0, 0), coding: Coding::One(0), ways: vec![], parts: vec![], mark: None, niche: None, mixed: false, odd: 0, done: false, inner: vec![], never: false }
    }
    /// For comparing two that are found in different ways.
    fn outline(&self) -> String {
        let parts: Vec<_> = self.parts.iter().map(|p| (p.off, p.scalar)).collect();
        format!("{:?} {:?} {:?} {:?} {:?} {parts:?} {:?} {:?}", self.layout, self.tag, self.tag_at, self.coding, self.ways, self.niche, (self.mark, self.mixed, self.odd, self.done, self.inner.len(), self.never))
    }
    /// Are there variants that do not have all the scalars?
    pub fn varies(&self) -> bool { self.tag != Ty::Unit && self.layout.scalars > 1 }
    /// Has the tag a scalar of its own?
    pub fn is_tagged(&self) -> bool { matches!(self.coding, Coding::Tag { .. }) }
    /// What to write to make it that variant. None if its own parts say so.
    pub fn number(&self, way: u32) -> Option<u64> {
        match self.coding {
            Coding::One(_) => None,
            Coding::Tag { .. } => Some(way as u64),
            Coding::Niche { start, first, count, data } => (way != data && way.wrapping_sub(first) < count).then(|| start + (way - first) as u64),
        }
    }
    /// Which variant that number stands for.
    pub fn way(&self, number: u64) -> u32 {
        match self.coding {
            Coding::One(way) => way,
            Coding::Tag { .. } => number.min(u32::MAX as u64 - 1) as u32,
            Coding::Niche { start, first, count, data } => if number.wrapping_sub(start) < count as u64 { first + (number - start) as u32 } else { data },
        }
    }
}
/// Offset in bytes, and in scalars.
#[derive(Clone, Copy, Debug)]
pub struct Part { pub ty: Tv, pub off: u32, pub scalar: u32 }

/// Sizes stop growing at a value above every limit.
#[derive(Clone, Copy, Debug)]
pub struct Layout { pub size: u64, pub align: u32, pub scalars: u64 }
/// The layout of what is too big to have one.
pub const TOO_MUCH: Layout = Layout { size: u64::MAX / 4, align: 1, scalars: u64::MAX / 4 };

/// What the layout of a type depends on, for each of its parts.
#[derive(Clone)]
struct Piece {
    l: Layout,
    niche: Option<Niche>,
    mixed: bool,
    odd: u32,
    never: bool,
    done: bool,
    /// Of what it is made of, if that is not kept with the type.
    inner: Option<Rc<Shape>>,
}
impl Piece {
    fn plain(l: Layout) -> Piece { Piece { l, niche: None, mixed: false, odd: 0, never: false, done: true, inner: None } }
    fn shaped(s: &Rc<Shape>, done: bool) -> Piece { Piece { l: s.layout, niche: s.niche, mixed: s.mixed, odd: s.odd, never: s.never, done, inner: if done { None } else { Some(s.clone()) } } }
    fn room(&self) -> u64 { self.niche.map_or(0, |n| n.count) }
}

/// What a declaration says about its layout.
#[derive(Clone, Copy, Default)]
pub struct Said {
    /// It is an enum, `Option` or `Result`.
    pub choice: bool,
    pub marked: bool,
    /// The library knows where the fields are.
    pub fixed: bool,
    /// The type of the numbers, by `#[repr(..)]`.
    pub number: Option<Ty>,
    /// The least and the highest number of a variant, if they are not just counted.
    pub range: Option<(i64, i64)>,
}

/// Where the fields of one variant or struct are.
struct Placed { size: u64, align: u32, niche: Option<(usize, Niche)> }
/// Put fields one after the other, in the order that rustc chooses: `late` prefers niches near the end.
/// Behind a tag (`from`: size and alignment) the small ones come first.
fn place_in(pieces: &[Piece], fixed: bool, from: Option<(u64, u32)>, late: bool, offs: &mut [u64]) -> Placed {
    // Few are sorted without asking for memory.
    let (mut few, mut many) = ([0, 1, 2, 3, 4, 5, 6, 7], vec![]);
    let order: &mut [u32] = if pieces.len() <= few.len() { &mut few[..pieces.len()] } else { many.extend(0..pieces.len() as u32); &mut many };
    // Nothing to choose if they are all alike.
    let alike = |a: &Piece, b: &Piece| (a.l.size, a.l.align, a.niche.is_none(), b.niche.is_none()) == (b.l.size, b.l.align, true, true);
    if !fixed && pieces.len() > 1 && !pieces[1..].iter().all(|p| alike(p, &pieces[0])) {
        let most_align = pieces.iter().map(|p| p.l.align).max().unwrap_or(1).trailing_zeros();
        let most_room = pieces.iter().map(Piece::room).max().unwrap_or(0);
        let group = |p: &Piece| {
            let align = p.l.align.trailing_zeros();
            let by_size = (p.l.align as u64).max(p.l.size).trailing_zeros();
            if most_room == 0 { by_size } else if !late { most_align.min(by_size) } else if p.room() == most_room { align } else { by_size }
        };
        if from.is_some() { order.sort_by_key(|&i| { let p = &pieces[i as usize]; (group(p), p.room()) }) } else {
            order.sort_by_key(|&i| {
                let p = &pieces[i as usize];
                let inner = p.niche.map_or(0, |n| if late { !(p.l.size - n.ty.size() as u64 - n.off as u64) } else { n.off as u64 });
                (Reverse(group(p)), if late { p.room() } else { !p.room() }, inner)
            });
        }
    }
    let (mut at, mut align) = from.map_or((0, 1), |(size, align)| (size, align));
    let mut niche: Option<(usize, Niche)> = None;
    for &mut i in order {
        let p = &pieces[i as usize];
        at = at.next_multiple_of(p.l.align as u64);
        align = align.max(p.l.align);
        offs[i as usize] = at;
        if let Some(n) = p.niche && niche.is_none_or(|(_, old)| n.count > old.count || late && n.count == old.count) && at < u32::MAX as u64 { niche = Some((i as usize, n.at(at))) }
        at = (at + p.l.size).min(TOO_MUCH.size);
    }
    Placed { size: at.next_multiple_of(align as u64), align, niche }
}
/// The same without a tag. If the niche is not at an edge, see whether it can be nearer to one, for the sake of other variants.
fn place(pieces: &[Piece], fixed: bool, offs: &mut [u64]) -> Placed {
    let all = place_in(pieces, fixed, None, false, offs);
    let Some((_, n)) = all.niche.filter(|_| !fixed && pieces.len() > 1) else { return all };
    let (head, len) = (n.off as u64, n.ty.size() as u64);
    if head == 0 || all.size == head + len { return all }
    let mut other = offs.to_vec();
    let late = place_in(pieces, fixed, None, true, &mut other);
    let Some((_, m)) = late.niche else { return all };
    if head <= late.size - m.off as u64 - m.ty.size() as u64 { return all }
    offs.copy_from_slice(&other);
    late
}
/// The smallest unsigned type of at least so many bytes.
fn tag_type(size: u64) -> Ty { match size { 0 | 1 => Ty::U8, 2 => Ty::U16, 3 | 4 => Ty::U32, _ => Ty::U64 } }
pub fn highest(ty: Ty) -> u64 { if ty.size() >= 8 { u64::MAX } else { (1 << (8 * ty.size())) - 1 } }

impl<'s> Types<'s> {
    /// Of a type with a size.
    pub fn layout(&self, vars: &Vars, t: Tv) -> Layout {
        let t = vars.settle(t);
        if t < PRIMS && !is_128_ty(t) { let ty = machine(t); return Layout { size: ty.size() as u64, align: ty.size().max(1), scalars: (ty != Ty::Unit) as u64 } }
        if let Some(s) = self.as_struct(t) { return s.shape.get().map_or_else(|| self.shape_of(vars, s).layout, |s| s.layout) }
        if t >= DEF && let Some(Some(s)) = self.shapes.borrow().get((t - DEF) as usize) { return s.layout }
        let words = match self.get(t).map(|d| (d.kind, d.elem)) {
            Some((Kind::Vec | Kind::String, _)) => 3,
            Some((Kind::RefStr, _)) => 2,
            Some((Kind::Ref | Kind::RefMut, of)) => self.pointer_words(vars, of),
            _ => return self.piece(vars, t).l,
        };
        Layout { size: 8 * words, align: 8, scalars: words }
    }
    fn piece(&self, vars: &Vars, t: Tv) -> Piece {
        let t = vars.settle(t);
        if let Some(s) = self.as_struct(t) {
            let shape = self.shape_of(vars, s);
            return Piece { inner: None, ..Piece::shaped(&shape, s.shape.get().is_some()) };
        }
        let Some(d) = self.get(t) else {
            // Of a type that is not known, nothing is laid out.
            if is_param(t) { return Piece::plain(Layout { size: 8, align: 8, scalars: 1 }) }
            if is_128_ty(t) { return Piece::plain(Layout { size: 16, align: 16, scalars: 2 }) }
            let ty = machine(t.min(PRIMS - 1));
            let niche = match t {
                BOOL => Some(Niche { off: 0, scalar: 0, ty: Ty::U8, low: 2, count: 254 }),
                CHAR => Some(Niche { off: 0, scalar: 0, ty: Ty::U32, low: 0x11_0000, count: (1 << 32) - 0x11_0000 }),
                _ => None,
            };
            return Piece { l: Layout { size: ty.size() as u64, align: ty.size().max(1), scalars: (ty != Ty::Unit) as u64 }, niche, ..Piece::plain(TOO_MUCH) };
        };
        let (words, niche) = match d.kind {
            Kind::Array => {
                let e = self.piece(vars, d.elem);
                // Of a length that is not known, nothing is laid out.
                let len = if is_open(d.len) { 1 } else { d.len };
                if len == MOST_LEN { return Piece::plain(TOO_MUCH) }
                let times = |n: u64| n.saturating_mul(len).min(u64::MAX / 4);
                let niche = e.niche.filter(|_| len > 0 && !is_open(d.len));
                return Piece { l: Layout { size: times(e.l.size), align: e.l.align, scalars: times(e.l.scalars) }, niche, never: e.never && len > 0, done: e.done && !is_open(d.len) && !is_var(d.elem), ..e };
            }
            // By the address. The capacity is 0 where nothing is any more. The length may be any number, if the elements have no size.
            Kind::Vec | Kind::String => (3, Niche { low: 1 << 63, count: HIGHEST - (1 << 63), ..ADDRESS }),
            Kind::RefStr => (2, ADDRESS),
            Kind::Fault => return Piece { niche: Some(Niche { off: 0, scalar: 0, ty: Ty::U8, low: 128, count: 128 }), ..Piece::plain(Layout { size: 1, align: 1, scalars: 1 }) },
            // Only what may be one of several things shares memory. For the others no shape is needed.
            k if k.is_compound() => return self.compound_shape(vars, t, d).map_or(Piece { done: false, ..Piece::plain(TOO_MUCH) }, |s| Piece::shaped(&s, s.done)),
            _ => {
                let words = self.pointer_words(vars, d.elem);
                return Piece { niche: Some(ADDRESS), done: !is_var(d.elem) && !is_param(d.elem), ..Piece::plain(Layout { size: 8 * words, align: 8, scalars: words }) };
            }
        };
        Piece { niche: Some(niche), ..Piece::plain(Layout { size: 8 * words, align: 8, scalars: words }) }
    }
    /// The shape of the tuple, `Option` or `Result` `t`. It is made once for each type, unless something in that is still open.
    pub fn compound_shape(&self, vars: &Vars, t: Tv, d: Def) -> Option<Rc<Shape>> {
        let at = (t - DEF) as usize;
        if let Some(Some(s)) = self.shapes.borrow().get(at) { return Some(s.clone()) }
        if self.is_many(self.parts_of(d)) { return None }
        let shape = Rc::new(self.arrange(vars, d)?);
        if shape.done {
            let mut all = self.shapes.borrow_mut();
            if all.len() <= at { all.resize(self.defs.len(), None) }
            all[at] = Some(shape.clone());
        }
        Some(shape)
    }
    /// Instead of the shape of one that is too big, which is reported elsewhere: everything has its place, but no room.
    pub fn no_shape(&self, vars: &Vars, t: Tv) -> Shape {
        let Some(d) = self.get(t) else { return Shape::empty(Layout { size: 0, align: 1, scalars: 0 }) };
        let parts: Vec<Part> = self.parts_of(d).iter().map(|t| Part { ty: vars.settle(*t), off: 0, scalar: 0 }).collect();
        let n = parts.len() as u32;
        let ways = match d.kind { Kind::Option => vec![(0, 0), (0, n)], Kind::Result => vec![(0, 1), (1, n.max(1) - 1)], _ => vec![(0, n)] };
        Shape { ways, parts, ..Shape::empty(Layout { size: 0, align: 1, scalars: 0 }) }
    }
    /// How many words something has that leads to a value of type `of`. Beside the address of a list stands its length, and
    /// beside that of a `dyn` its table.
    fn pointer_words(&self, vars: &Vars, of: Tv) -> u64 { 1 + self.is_unsized(vars.settle(of)) as u64 }
    /// Do different scalars lie at the same bytes somewhere in a value of this type?
    /// If so, which types lie where another variant has an address or a length?
    pub fn mixed(&self, vars: &Vars, t: Tv) -> Option<u32> {
        let t = vars.settle(t);
        if t < STRUCT { return None }
        if let Some(s) = self.as_struct(t).and_then(|s| s.shape.get()) { return s.mixed.then_some(s.odd) }
        if self.get(t).is_some_and(|d| d.kind < Kind::Tuple && d.kind != Kind::Array) { return None }
        let p = self.piece(vars, t);
        p.mixed.then_some(p.odd)
    }
    pub fn too_big(l: Layout) -> bool { l.size > MAX_SIZE }
    pub fn is_too_big(&self, vars: &Vars, t: Tv) -> bool {
        let most = self.at_most(Some(vars), t, 6);
        debug_assert!(most > MAX_SIZE || self.layout(vars, t).size <= most, "{} is larger than {most}", self.show(vars, t));
        most > MAX_SIZE && Self::too_big(self.layout(vars, t))
    }
    /// A number of bytes that something with these parts does not exceed, however they are laid out: with a tag, a mark, and room
    /// before each part.
    pub fn most_of(&self, parts: &[Tv]) -> u64 { self.sum_of(None, parts, 6) }
    fn sum_of(&self, vars: Option<&Vars>, parts: &[Tv], deep: u32) -> u64 { parts.iter().fold(48, |n: u64, t| n.saturating_add(self.at_most(vars, *t, deep)).saturating_add(16)) }
    /// The same for a type. If it is not easy to tell, the highest number. `deep`: how far to look into it.
    fn at_most(&self, vars: Option<&Vars>, t: Tv, deep: u32) -> u64 {
        if t < PRIMS { return 16 }
        if is_var(t) {
            // Without `vars` it may be a variable of another function. What is still open counts as a number.
            let Some(vars) = vars.filter(|v| ((t - VAR) as usize) < v.0.len()) else { return u64::MAX };
            let t = vars.find(t);
            return if is_var(t) { 16 } else { self.at_most(Some(vars), t, deep) };
        }
        if let Some(s) = self.as_struct(t) { return if instance::is_box(s.sym) { 16 } else { s.most } }
        let Some(d) = self.get(t) else { return 16 };
        match d.kind {
            Kind::Array => { let len = if is_open(d.len) { 1 } else { d.len }; if deep == 0 { u64::MAX } else { self.at_most(vars, d.elem, deep - 1).saturating_mul(len) } }
            k if k.is_compound() => {
                if let Some(Some(s)) = self.shapes.borrow().get((t - DEF) as usize) { return s.layout.size }
                if deep == 0 { u64::MAX } else { self.sum_of(vars, self.parts_of(d), deep - 1) }
            }
            _ => 24,
        }
    }

    /// The shape of a struct or enum.
    pub fn shape_of(&self, vars: &Vars, s: &Struct) -> Rc<Shape> {
        if let Some(shape) = s.shape.get() { return shape.clone() }
        let types: Vec<Tv> = self.fields_of(s).iter().map(|f| f.ty).collect();
        let shape = Rc::new(self.shape_with(vars, s, &types, s.variants.map(|_| self.variants_of(s))).unwrap_or(Shape::empty(TOO_MUCH)));
        // While something in it is open, it may still change.
        if s.is_done() && !s.args.iter().any(|a| self.any(vars, *a, &is_var)) { let _ = s.shape.set(shape.clone()); }
        shape
    }
    /// The same with these fields and variants.
    pub fn shape_with(&self, vars: &Vars, s: &Struct, types: &[Tv], variants: Option<&[Variant]>) -> Option<Shape> {
        if instance::is_box(s.sym) {
            // An address, and for a `dyn` that of its table, for a slice or text its length.
            let words = self.pointer_words(vars, s.args[0]);
            let parts = (0..words as u32).map(|i| Part { ty: USIZE, off: 8 * i, scalar: i }).collect();
            return Some(Shape { ways: vec![(0, words as u32)], parts, niche: Some(ADDRESS), ..Shape::empty(Layout { size: 8 * words, align: 8, scalars: words }) });
        }
        let mut said = Said { choice: variants.is_some(), marked: s.marked(), fixed: is_std(s.sym) || s.closure.is_some(), ..Said::default() };
        let (whole, list): (_, Vec<&[Tv]>) = ([types], match variants {
            None => vec![],
            Some(all) => {
                let of = self.numbers_of(s);
                if of != ISIZE { said.number = Some(machine(of)) }
                let numbers = || all.iter().map(|v| v.number as i64);
                said.range = numbers().min().zip(numbers().max());
                all.iter().map(|v| &types[v.first as usize..][..v.count as usize]).collect()
            }
        });
        let mut shape = self.shape(vars, if variants.is_some() { &list } else { &whole }, said)?;
        // What changes behind a `&` must not say anything about what is around it.
        if instance::is_cell(s.sym, self.sigs) { shape.niche = None }
        // One of the library's that stands for a pointer.
        if self.is_function_pointer(s) && shape.niche.is_none() { shape.niche = Some(ADDRESS) }
        Some(shape)
    }

    /// The shape of a tuple, `Option` or `Result`.
    fn arrange(&self, vars: &Vars, d: Def) -> Option<Shape> {
        let (parts, choice) = (self.parts_of(d), Said { choice: true, ..Said::default() });
        match d.kind {
            Kind::Option => {
                let s = self.shape_of_option(vars, parts[0]);
// With something open in it, the shapes of the parts would be made twice at every level.
                debug_assert!(s.as_ref().is_none_or(|s| !s.done || self.shape(vars, &[&[], parts], choice).is_some_and(|o| o.outline() == s.outline())));
                s
            }
            Kind::Result => self.shape(vars, &[&parts[..1], &parts[1..]], choice),
            _ => self.shape(vars, &[parts], Said::default()),
        }
    }
    /// The shape of the `Option` of a type: what `shape` finds for no part and this one, only sooner, as there are many of them.
    fn shape_of_option(&self, vars: &Vars, t: Tv) -> Option<Shape> {
        let ty = vars.settle(t);
        let p = self.piece(vars, ty);
        if Self::too_big(p.l) { return None }
        if p.never || vars.find(t) == NEVER || p.l.size == 0 { return self.shape(vars, &[&[], &[t]], Said { choice: true, ..Said::default() }) }
        let (coding, tag, tag_at, niche, layout, off, scalar);
        if let Some((n, (start, left))) = p.niche.and_then(|n| Some((n, n.take(1)?))) {
            (coding, tag, tag_at) = (Coding::Niche { start, first: 0, count: 1, data: 1 }, n.ty, (n.off, n.scalar));
            (niche, layout, off, scalar) = (Some(left).filter(|n| n.count > 0), p.l, 0, 0);
        } else {
            // The tag takes all the room before the value.
            (coding, tag, tag_at) = (Coding::Tag { gone: None }, tag_type(p.l.align.min(8) as u64), (0, 0));
            niche = Some(Niche { off: 0, scalar: 0, ty: tag, low: 2, count: highest(tag) - 1 });
            layout = Layout { size: (p.l.align as u64 + p.l.size).next_multiple_of(p.l.align as u64), align: p.l.align, scalars: 1 + p.l.scalars };
            (off, scalar) = (p.l.align, 1);
            if Self::too_big(layout) { return None }
        }
        let (parts, inner) = (vec![Part { ty, off, scalar }], if p.inner.is_some() { vec![p.inner] } else { vec![] });
        Some(Shape { layout, tag, tag_at, coding, ways: vec![(0, 0), (0, 1)], parts, mark: None, niche, mixed: p.mixed, odd: p.odd, done: p.done && !is_var(t), inner, never: false })
    }
    /// The shape of something that has the parts of one of these. None if it is too big.
    fn shape(&self, vars: &Vars, ways: &[&[Tv]], said: Said) -> Option<Shape> {
        let count = ways.iter().map(|w| w.len()).sum();
        let (mut parts, mut pieces, mut offs) = (Vec::with_capacity(count), Vec::with_capacity(count), vec![0u64; count]);
        let mut spans: Vec<(u32, u32)> = Vec::with_capacity(ways.len());
        let mut shape = Shape { done: true, ..Shape::empty(TOO_MUCH) };
        for types in ways {
            spans.push((parts.len() as u32, types.len() as u32));
            for &t in *types {
                let ty = vars.settle(t);
                let mut p = self.piece(vars, ty);
                p.never |= vars.find(t) == NEVER;
                if Self::too_big(p.l) { return None }
                shape.done &= p.done && !is_var(t);
                shape.mixed |= p.mixed;
                shape.odd |= p.odd;
                if p.inner.is_some() { shape.inner.resize(count, None); shape.inner[pieces.len()] = p.inner.clone() }
                parts.push(Part { ty, off: 0, scalar: 0 });
                pieces.push(p);
            }
        }
        let range = |w: usize| spans[w].0 as usize..(spans[w].0 + spans[w].1) as usize;
        // Variants without any value, that would not take room either, are as good as not there.
        let never = |w: usize| pieces[range(w)].iter().any(|p| p.never);
        let absent = |w: usize| never(w) && pieces[range(w)].iter().all(|p| p.l.size == 0);
        let mut there = (0..ways.len()).filter(|&w| !said.choice || !absent(w));
        let (way, more) = (there.next(), there.next().is_some());
        shape.never = (0..ways.len()).all(never);
        let several = said.choice && (more || said.number.is_some() && way.is_some());
        let (size, align, mut data);
        // The scalars before those of the parts: the tag and the mark.
        let mut first = 0;
        if !several {
            shape.coding = Coding::One(way.unwrap_or(0) as u32);
            if let Some(way) = way {
                let r = range(way);
                let placed = if said.marked {
                    (shape.mark, first) = (Some((0, 0)), 1);
                    place_in(&pieces[r.clone()], said.fixed, Some((8, 8)), false, &mut offs[r.clone()])
                } else { place(&pieces[r.clone()], said.fixed, &mut offs[r.clone()]) };
                (size, align) = (placed.size, placed.align);
                data = placed.niche.map(|(i, n)| (r.start + i, n));
            } else { (size, align, data) = (0, 1, None) }
        } else {
            let niched = if said.marked || said.number.is_some() { None } else { self.fill_niche(&pieces, &spans, &absent, said.fixed, &offs) };
            // With a tag.
            let (low, high) = said.range.unwrap_or((0, ways.len() as i64 - 1));
            let fits = |bytes: u32| { let bits = 8 * bytes; bits == 64 || if low >= 0 { high < 1 << bits } else { low >= -(1 << (bits - 1)) && high < 1 << (bits - 1) } };
            let least = [1u32, 2, 4].into_iter().find(|&n| fits(n)).unwrap_or(8);
            let least = said.number.map_or(least, |t| t.size());
            let fixed = said.fixed || said.number.is_some();
            if said.marked { shape.mark = Some((8, 1)) }
            let from = if said.marked { (16, 8) } else { (least as u64, least) };
            let (mut most, mut widest, mut room) = (from.0, from.1, 8);
            for w in 0..ways.len() {
                let placed = place_in(&pieces[range(w)], fixed, Some(from), false, &mut offs[range(w)]);
                (most, widest) = (most.max(placed.size), widest.max(placed.align));
                let first = range(w).filter(|&i| pieces[i].l.size > 0 || pieces[i].l.align > 1).min_by_key(|&i| offs[i]);
                if let Some(i) = first { room = room.min(pieces[i].l.align) }
            }
            // The tag may take all the room up to the first field.
            if said.marked || said.number.is_some() || pieces.iter().all(|p| p.l.size == 0) { room = least }
            let tag = tag_type(least.max(room) as u64);
            most = most.next_multiple_of(widest as u64);
            // What is moved away needs a number, unless some variant has nothing that could be.
            let owns = |w: usize| parts[range(w)].iter().any(|p: &Part| self.owns(vars, p.ty));
            let gone = (ways.len() as u64 <= highest(tag) && (0..ways.len()).all(owns)).then_some(ways.len() as u64);
            let used = ways.len() as u64 + gone.is_some() as u64;
            // As many as rustc has, for which the numbers of the variants count.
            let left = (highest(tag) as i128 - high as i128 + low as i128).min(highest(tag) as i128 + 1 - used as i128).max(0) as u64;
            let niche = Some(Niche { off: 0, scalar: 0, ty: tag, low: used, count: left }).filter(|n| n.count > 0 && !said.marked);
            match niched {
                Some(n) if n.size < most || n.size == most && n.niche.count > left => {
                    (size, align, data) = (n.size, n.align, Some((n.part, n.niche)));
                    (offs, shape.coding, shape.tag) = (n.offs, n.coding, n.niche.ty);
                }
                _ => {
                    (size, align, data) = (most, widest, None);
                    (shape.coding, shape.tag, shape.niche) = (Coding::Tag { gone }, tag, niche);
                    first = 1 + said.marked as u64;
                }
            }
        }
        // Now that it is clear where everything is: which scalars it is made of.
        let mut scalars = first;
        // Where there is something already, and the variant that used it last.
        let mut spots: Vec<(usize, u32)> = vec![];
        // The scalars of the parts as far as they were asked for, and where those of each are. Of more than that many nothing is in locals.
        const MOST: u64 = 32;
        let (mut lists, mut at): (Vec<(Ty, u32)>, Vec<Option<(u32, u32)>>) = (vec![], vec![]);
        let list_of = |k: usize, parts: &[Part], lists: &mut Vec<(Ty, u32)>, at: &mut Vec<Option<(u32, u32)>>| {
            if at.is_empty() { at.resize(count, None) }
            let (from, to) = *at[k].get_or_insert_with(|| {
                let from = lists.len() as u32;
                self.scalars_in(vars, parts[k].ty, pieces[k].inner.as_ref(), 0, lists);
                (from, lists.len() as u32)
            });
            from as usize..to as usize
        };
        for w in 0..ways.len() {
            for i in range(w) {
                let (l, off) = (pieces[i].l, offs[i] as u32);
                (parts[i].off, parts[i].scalar) = (off, scalars as u32);
                if ways.len() == 1 { scalars += l.scalars; continue }
                if l.scalars == 0 { continue }
                // The same scalars at the same distances serve both.
                let mut alike = |k: usize| {
                    let (a, b) = (pieces[k].l, l);
                    parts[k].ty == parts[i].ty || (a.size, a.align, a.scalars) == (b.size, b.align, b.scalars) && a.scalars <= MOST && {
                        let (x, y) = (list_of(k, &parts, &mut lists, &mut at), list_of(i, &parts, &mut lists, &mut at));
                        lists[x] == lists[y]
                    }
                };
                if let Some(spot) = spots.iter_mut().find(|s| s.1 != w as u32 && offs[s.0] == offs[i] && alike(s.0)) {
                    spot.1 = w as u32;
                    parts[i].scalar = parts[spot.0].scalar;
                    continue;
                }
                scalars += l.scalars;
                for &(k, _) in spots.iter().filter(|s| s.1 != w as u32 && offs[s.0] < offs[i] + l.size && offs[i] < offs[s.0] + pieces[s.0].l.size) {
                    shape.mixed = true;
                    if l.scalars > MOST || pieces[k].l.scalars > MOST { shape.odd = !0; continue }
                    let (x, y) = (list_of(k, &parts, &mut lists, &mut at), list_of(i, &parts, &mut lists, &mut at));
                    for x in &lists[x] {
                        for y in &lists[y.clone()] {
                            let (a, b) = (x.1 + parts[k].off, y.1 + off);
                            if (x.0 == Ty::Usize) == (y.0 == Ty::Usize) || a >= b + y.0.size() || b >= a + x.0.size() { continue }
                            shape.odd |= 1 << (if x.0 == Ty::Usize { y.0 } else { x.0 }) as u32;
                        }
                    }
                }
                spots.push((i, w as u32));
            }
        }
        if let Some((i, n)) = &mut data {
            n.scalar += parts[*i].scalar;
            if matches!(shape.coding, Coding::Niche { .. }) { shape.tag_at = (n.off, n.scalar) }
            shape.niche = Some(*n).filter(|n| n.count > 0);
        }
        (shape.ways, shape.parts) = (spans, parts);
        shape.layout = Layout { size, align, scalars };
        (!Self::too_big(shape.layout)).then_some(shape)
    }
    /// Let numbers that the largest variant never has stand for the others, if these have room before or behind
    /// that number.
    fn fill_niche(&self, pieces: &[Piece], spans: &[(u32, u32)], absent: &impl Fn(usize) -> bool, fixed: bool, offs: &[u64]) -> Option<Filled> {
        // Without a niche in any of them there is no need to look closer.
        if pieces.iter().all(|p| p.niche.is_none()) { return None }
        let mut offs = offs.to_vec();
        let placed: Vec<Placed> = spans.iter().map(|&(from, n)| { let r = from as usize..(from + n) as usize; place(&pieces[r.clone()], fixed, &mut offs[r]) }).collect();
        let align = placed.iter().map(|p| p.align).max().unwrap_or(1);
        let data = (0..placed.len()).max_by_key(|&w| placed[w].size)?;
        let first = (0..placed.len()).find(|&w| w != data && !absent(w))?;
        let last = (0..placed.len()).rfind(|&w| w != data && !absent(w))?;
        let count = last - first + 1;
        let (i, niche) = placed[data].niche?;
        let (start, left) = niche.take(count as u64)?;
        let size = placed[data].size.next_multiple_of(align as u64);
        for (w, p) in placed.iter().enumerate() {
            if w == data || p.size <= niche.off as u64 { continue }
            let by = (niche.off as u64 + niche.ty.size() as u64).next_multiple_of(p.align as u64);
            if by + p.size > size { return None }
            for off in &mut offs[spans[w].0 as usize..][..spans[w].1 as usize] { *off += by }
        }
        let coding = Coding::Niche { start, first: first as u32, count: count as u32, data: data as u32 };
        Some(Filled { size, align, part: spans[data].0 as usize + i, niche: left, coding, offs })
    }
    /// The scalars in a value of type `t`, with their offsets from `off`.
    pub fn scalars(&self, vars: &Vars, t: Tv, off: u32, out: &mut Vec<(Ty, u32)>) { self.scalars_in(vars, t, None, off, out) }
    /// `inner`: see `Piece`.
    fn scalars_in(&self, vars: &Vars, t: Tv, inner: Option<&Rc<Shape>>, off: u32, out: &mut Vec<(Ty, u32)>) {
        let t = vars.settle(t);
        if is_128_ty(t) { out.push((Ty::U64, off)); out.push((Ty::U64, off + 8)); return }
        if t < PRIMS { if t != UNIT && t != NEVER { out.push((machine(t), off)) } return }
        if let Some(s) = self.as_struct(t) { return self.scalars_of(vars, &self.shape_of(vars, s), off, out) }
        let Some(d) = self.get(t) else { return };
        if d.kind.is_compound() {
            if let Some(s) = inner { return self.scalars_of(vars, s, off, out) }
            if let Some(s) = self.compound_shape(vars, t, d) { self.scalars_of(vars, &s, off, out) }
            return;
        }
        if d.kind == Kind::Fault { return out.push((Ty::U8, off)) }
        if d.kind != Kind::Array {
            for i in 0..self.layout(vars, t).scalars as u32 { out.push((Ty::Usize, off + 8 * i)) }
            return;
        }
        if is_open(d.len) || d.len == 0 { return }
        let (e, first) = (if let Some(s) = inner && !matches!(self.kind(vars.settle(d.elem)), Some(Kind::Array)) { s.layout } else { self.layout(vars, d.elem) }, out.len());
        if e.scalars == 0 { return }
        // The others are as the first.
        self.scalars_in(vars, d.elem, inner, off, out);
        let end = out.len();
        for i in 1..d.len as u32 { for k in first..end { let (ty, at) = out[k]; out.push((ty, at + i * e.size as u32)) } }
    }
    pub fn scalars_of(&self, vars: &Vars, s: &Shape, off: u32, out: &mut Vec<(Ty, u32)>) {
        let before = out.len();
        if s.is_tagged() { out.push((s.tag, off)) }
        if let Some((at, _)) = s.mark { out.push((Ty::Usize, off + at)) }
        if s.parts.len() > 1 && self.is_enough(1) { return }
        // What shares memory with an earlier part is listed there.
        for (i, p) in s.parts.iter().enumerate() {
            if p.scalar as usize == out.len() - before { self.scalars_in(vars, p.ty, s.inner.get(i).and_then(Option::as_ref), off + p.off, out) }
        }
        // Where something else lies over a bool, its byte may be any.
        if s.mixed && out.len() - before <= crate::lower::SHORT as usize {
            let list = &mut out[before..];
            for i in 0..list.len() {
                let (ty, at) = list[i];
                if ty == Ty::Bool && list.iter().enumerate().any(|(k, o)| k != i && o.1 <= at && at < o.1 + o.0.size()) { list[i].0 = Ty::U8 }
            }
        }
        // A bool that may be 2 is none.
        if s.tag != Ty::Unit && let Some(tag) = out.get_mut(before + s.tag_at.1 as usize) { tag.0 = s.tag }
    }
}
struct Filled { size: u64, align: u32, part: usize, niche: Niche, coding: Coding, offs: Vec<u64> }
