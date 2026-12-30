//! How large rustc makes a type, for `size_of` and `align_of`: what Pon does itself (`layout`) is nearly always the same, but a program
//! may only see what rustc says. What is not known for certain is refused.
//!
//! The rules are those of `rustc_abi`: `place` is its `univariant`, `choose` its `layout_of_enum`.
use crate::instance::{is_box, is_std};
use crate::types::*;
use crate::{Sig, Type};
use std::cmp::Reverse;

/// The number at `off`, `size` bytes long, has `count` values that nothing uses.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Niche { off: u64, size: u64, count: u128 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exact { pub size: u64, pub align: u64, niche: Option<Niche>, /** There is no value of it. */ never: bool }
impl Exact {
    const fn plain(size: u64, align: u64) -> Exact { Exact { size, align, niche: None, never: false } }
    const fn with(self, off: u64, size: u64, count: u128) -> Exact { Exact { niche: Some(Niche { off, size, count }), ..self } }
    fn room(&self) -> u128 { self.niche.map_or(0, |n| n.count) }
    fn is_nothing(&self) -> bool { self.size == 0 && self.align == 1 }
}
/// So many words, of which the first is an address, which is not 0.
fn address(words: u64) -> Exact { Exact::plain(8 * words, 8).with(0, 8, 1) }
/// An address and a capacity. This, which is at most `isize::MAX`, comes first.
const BUFFER: Exact = Exact::plain(16, 8).with(0, 8, 1 << 63);
/// Less than a second in nanoseconds, after a number of seconds.
const TIME: Exact = Exact::plain(16, 8).with(8, 4, (1 << 32) - 1_000_000_000);

/// What stands before the fields of a variant: the tag.
type Before = Option<(u64, u64)>;
/// Which fields stand in the order in which they are written: all, only the last, which may have no size in Rust, or none.
#[derive(Clone, Copy, PartialEq)]
enum Fixed { All, Last, None }
fn place_in(all: &[Exact], fixed: Fixed, before: Before, late: bool) -> Exact {
    let mut order: Vec<&Exact> = all.iter().collect();
    if fixed != Fixed::All {
        let free = all.len() - (fixed == Fixed::Last && !all.is_empty()) as usize;
        let (all, order) = (&all[..free], &mut order[..free]);
        let most_align = all.iter().map(|p| p.align).max().unwrap_or(1).trailing_zeros();
        let most_room = all.iter().map(Exact::room).max().unwrap_or(0);
        let group = |p: &Exact| {
            let by_size = p.align.max(p.size).trailing_zeros();
            if most_room == 0 { by_size } else if !late { most_align.min(by_size) } else if p.room() == most_room { p.align.trailing_zeros() } else { by_size }
        };
        if before.is_some() { order.sort_by_key(|p| (group(p), p.room())) } else {
            order.sort_by_key(|p| {
                let inner = p.niche.map_or(0, |n| if late { !(p.size - n.size - n.off) } else { n.off });
                (Reverse(group(p)), if late { p.room() } else { !p.room() }, inner)
            });
        }
    }
    let (mut at, mut align) = before.unwrap_or((0, 1));
    let mut niche: Option<Niche> = None;
    for p in order {
        at = at.next_multiple_of(p.align);
        align = align.max(p.align);
        if let Some(n) = p.niche && niche.is_none_or(|old| n.count > old.count || late && n.count == old.count) { niche = Some(Niche { off: at + n.off, ..n }) }
        at += p.size;
    }
    Exact { size: at.next_multiple_of(align), align, niche, never: all.iter().any(|p| p.never) }
}
/// Where the first field behind the tag begins that takes room: how far that is aligned.
fn first_align(all: &[Exact], fixed: bool) -> Option<u64> {
    let mut order: Vec<&Exact> = all.iter().collect();
    if !fixed {
        let most_align = all.iter().map(|p| p.align).max().unwrap_or(1).trailing_zeros();
        let some = all.iter().any(|p| p.room() > 0);
        order.sort_by_key(|p| { let by_size = p.align.max(p.size).trailing_zeros(); (if some { most_align.min(by_size) } else { by_size }, p.room()) });
    }
    order.into_iter().find(|p| !p.is_nothing()).map(|p| p.align)
}
/// A struct, or a variant without a tag.
fn place(all: &[Exact], fixed: Fixed) -> Exact {
    let one = place_in(all, fixed, None, false);
    let Some(n) = one.niche.filter(|_| fixed != Fixed::All && all.len() > 1) else { return one };
    if n.off == 0 || one.size == n.off + n.size { return one }
    let other = place_in(all, fixed, None, true);
    match other.niche { Some(m) if n.off > other.size - m.off - m.size => other, _ => one }
}

/// What a `#[repr(..)]` says of an enum.
#[derive(Clone, Copy, Default)]
struct Said { /** Bytes of the numbers. */ number: Option<u64>, c: bool }
/// An enum with these variants, of which each has a number.
fn choose(ways: &[(Vec<Exact>, i128)], said: Said) -> Exact {
    let fixed = said.number.is_some() || said.c;
    let absent = |w: &(Vec<Exact>, i128)| w.0.iter().any(|p| p.never) && w.0.iter().all(Exact::is_nothing);
    let mut there = ways.iter().filter(|w| !absent(w));
    let Some(first) = there.next() else { return Exact { never: true, ..Exact::plain(0, 1) } };
    if there.next().is_none() && !fixed { return place(&first.0, Fixed::None) }
    let never = ways.iter().all(|w| w.0.iter().any(|p| p.never));
    let niched = if fixed { None } else { fill(ways, &absent) };
    let numbers = || ways.iter().filter(|w| said.c || !w.0.iter().any(|p| p.never)).map(|w| w.1);
    let (low, high) = (numbers().min().unwrap_or(0), numbers().max().unwrap_or(0));
    let fits = |bytes: u64| { let bits = 8 * bytes; if low >= 0 { high < 1 << bits } else { low >= -(1 << (bits - 1)) && high < 1 << (bits - 1) } };
    let least = said.number.unwrap_or_else(|| [1, 2, 4, 8].into_iter().find(|&n| fits(n) && (n >= 4 || !said.c)).unwrap_or(8));
    let (mut all, mut room) = (Exact { never, ..Exact::plain(0, 1) }, 256);
    for (parts, _) in ways {
        let placed = place_in(parts, if fixed { Fixed::All } else { Fixed::None }, Some((least, least)), false);
        (all.size, all.align) = (all.size.max(placed.size), all.align.max(placed.align));
        if let Some(align) = first_align(parts, fixed) { room = room.min(align) }
    }
    all.size = all.size.next_multiple_of(all.align);
    // The tag takes all the room before the first field.
    let tag = if fixed || room > 16 { least } else { least.max(room) };
    let left = if tag == 16 { u128::MAX } else { (1u128 << (8 * tag)) - 1 } - (high - low) as u128;
    if left > 0 { all = all.with(0, tag, left) }
    match niched { Some(n) if (n.size, Reverse(n.room())) < (all.size, Reverse(all.room())) => Exact { never, ..n }, _ => all }
}
/// Numbers that the largest variant never has stand for the others, if these have room beside it.
fn fill(ways: &[(Vec<Exact>, i128)], absent: &impl Fn(&(Vec<Exact>, i128)) -> bool) -> Option<Exact> {
    let placed: Vec<Exact> = ways.iter().map(|w| place(&w.0, Fixed::None)).collect();
    let align = placed.iter().map(|p| p.align).max()?;
    let data = (0..placed.len()).max_by_key(|&w| placed[w].size)?;
    let mut others = (0..placed.len()).filter(|&w| w != data && !absent(&ways[w]));
    let first = others.next()?;
    let count = (others.next_back().unwrap_or(first) - first + 1) as u128;
    let n = placed[data].niche.filter(|n| n.count >= count)?;
    let size = placed[data].size.next_multiple_of(align);
    let fits = |(w, p): (usize, &Exact)| w == data || p.size <= n.off || (n.off + n.size).next_multiple_of(p.align) + p.size <= size;
    if !placed.iter().enumerate().all(fits) { return None }
    Some(Exact { size, align, niche: Some(Niche { count: n.count - count, ..n }).filter(|n| n.count > 0), never: false })
}

type Res = Result<Exact, String>;
impl Types<'_> {
    /// The type itself, or that of the elements of a slice or text.
    pub fn each_of(&self, vars: &Vars, t: Tv) -> Tv {
        let t = vars.settle(t);
        match self.get(t) { Some(d) if d.kind == Kind::Slice => vars.settle(d.elem), Some(d) if d.kind == Kind::Str => U8, _ if self.is_unsized(t) && !self.is_object(t) => U8, _ => t }
    }
    /// Of a type with a size. The answer of rustc, or why it is not known here.
    pub fn exact(&self, vars: &Vars, t: Tv) -> Res { self.exact_in(vars, t, 0) }
    fn exact_in(&self, vars: &Vars, t: Tv, deep: u32) -> Res {
        let t = vars.find(t);
        if t == NEVER { return Ok(Exact { never: true, ..Exact::plain(0, 1) }) }
        let t = vars.settle(t);
        let nothing = |why: &str| Err(format!("how large `{}` is in Rust is not known here{why}", self.show(vars, t)));
        if deep > 100 || is_param(t) { return nothing("") }
        let of = |t: Tv| self.exact_in(vars, t, deep + 1);
        let words = |t: Tv| 1 + self.is_unsized(vars.settle(t)) as u64;
        if let Some(s) = self.as_struct(t) {
            if is_box(s.sym) { return Ok(address(words(s.args[0]))) }
            if self.is_function_pointer(s) { return Ok(address(1)) }
            if s.object || s.closure.is_some() { return nothing("; nor is that of a closure") }
            let fields: Vec<Tv> = self.fields_of(s).iter().map(|f| f.ty).collect();
            if is_std(s.sym) { return self.exact_std(vars, self.sigs.name(s.sym), &s.args, deep).unwrap_or_else(|| nothing("")) }
            let Some(Sig::Struct(sig)) = self.sigs.signature(s.sym) else { return nothing("") };
            if sig.repr & crate::item::ALIGN != 0 { return nothing(", because of `align(..)`") }
            let c = sig.repr & crate::item::C != 0;
            let parts = fields.iter().map(|f| of(*f)).collect::<Result<Vec<_>, _>>()?;
            let Some(_) = s.variants else {
                // The last field stays the last one if it may have no size, as in `struct A<T: ?Sized>(u8, T)`.
                let last = !c && parts.len() > 1 && match (&sig.generics, sig.fields.last()) {
                    (Some(g), Some(f)) => match &f.ty {
                        Type::Param(i) => g.is_loose(*i as usize),
                        // Something around it, which may have no size either.
                        Type::Of(o) if o.args.iter().any(|a| matches!(a, Type::Param(i) if g.is_loose(*i as usize))) => match o.name.trim_start_matches("::") {
                            "Box" | "Rc" | "Weak" | "Arc" | "ArcWeak" | "PhantomData" => false,
                            _ => return nothing(", because its last field may have no size"),
                        },
                        _ => false,
                    },
                    _ => false,
                };
                return Ok(place(&parts, if c { Fixed::All } else if last { Fixed::Last } else { Fixed::None }));
            };
            let numbers = self.numbers_of(s);
            let said = Said { c, number: (numbers != ISIZE || sig.repr & crate::item::NUMBER != 0).then(|| self.layout(vars, numbers).size) };
            if c && !parts.is_empty() { return nothing(", because of `#[repr(C)]`") }
            let ways: Vec<_> = self.variants_of(s).iter().map(|v| (parts[v.first as usize..][..v.count as usize].to_vec(), if numbers == crate::Prim::U64 as Tv || numbers == USIZE { v.number as i128 } else { v.number as i64 as i128 })).collect();
            return Ok(choose(&ways, said));
        }
        let Some(d) = self.get(t) else {
            if is_128_ty(t) { return Ok(Exact::plain(16, 16)) }
            let l = self.layout(vars, t);
            let l = Exact::plain(l.size, l.align as u64);
            return Ok(match t { BOOL => l.with(0, 1, 254), CHAR => l.with(0, 4, (1 << 32) - 0x11_0000), _ => l });
        };
        Ok(match d.kind {
            Kind::Array => {
                let e = of(d.elem)?;
                if is_open(d.len) { return nothing("") }
                let Some(size) = e.size.checked_mul(d.len).filter(|n| *n < 1 << 47) else { return nothing("") };
                Exact { size, align: e.align, niche: e.niche.filter(|_| d.len > 0), never: e.never && d.len > 0 }
            }
            Kind::Vec | Kind::String => place(&[BUFFER, Exact::plain(8, 8)], Fixed::None),
            Kind::RefStr => address(2),
            Kind::Ref | Kind::RefMut => address(words(d.elem)),
            Kind::Option => choose(&[(vec![], 0), (vec![of(self.parts_of(d)[0])?], 1)], Said::default()),
            Kind::Result => { let p = self.parts_of(d); choose(&[(vec![of(p[0])?], 0), (vec![of(p[1])?], 1)], Said::default()) }
            Kind::Tuple => place(&self.parts_of(d).iter().map(|t| of(*t)).collect::<Result<Vec<_>, _>>()?, Fixed::Last),
            Kind::Fault | Kind::Slice | Kind::Str => return nothing(""),
        })
    }
    /// Those of the library, whose fields here are others than in Rust.
    fn exact_std(&self, vars: &Vars, name: &str, args: &[Tv], deep: u32) -> Option<Res> {
        let of = |t: Tv| self.exact_in(vars, t, deep + 1);
        let words = |t: Tv| 1 + self.is_unsized(vars.settle(t)) as u64;
        let word = Exact::plain(8, 8);
        let windows = crate::instance::target_platform().os() == pon_ir::Os::Windows;
        macro_rules! some { ($e:expr) => { match $e { Ok(x) => x, Err(why) => return Some(Err(why)) } } }
        let all = |n: usize| args[..n].iter().map(|t| of(*t)).collect::<Result<Vec<_>, _>>();
        Some(Ok(match name {
            "Rc" | "Weak" | "Arc" | "ArcWeak" | "NonNull" => address(words(args[0])),
            "RawConst" | "RawMut" => Exact { niche: None, ..address(words(args[0])) },
            "ManuallyDrop" => some!(of(args[0])),
            "MaybeUninit" => { let t = some!(of(args[0])); Exact::plain(t.size, t.align) }
            "Cell" | "UnsafeCell" => Exact { niche: None, ..some!(of(args[0])) },
            "RefCell" => place(&[word, Exact { niche: None, ..some!(of(args[0])) }], Fixed::All),
            "OnceCell" => Exact { niche: None, ..choose(&[(vec![], 0), (vec![some!(of(args[0]))], 1)], Said::default()) },
            "Ref" | "RefMut" => place(&[address(words(args[0])), address(1)], Fixed::None),
            "Wrapping" | "Saturating" | "Reverse" | "RangeFrom" | "RangeTo" | "RangeToInclusive" => place(&some!(all(1)), Fixed::None),
            "Range" => { let t = some!(of(args[0])); place(&[t, t], Fixed::None) }
            "RangeInclusive" => { let t = some!(of(args[0])); place(&[t, t, Exact::plain(1, 1).with(0, 1, 254)], Fixed::None) }
            "RangeFull" | "PhantomData" | "FmtError" => Exact::plain(0, 1),
            "BinaryHeap" => place(&[BUFFER, word], Fixed::None),
            "VecDeque" => place(&[word, word, BUFFER], Fixed::None),
            "LinkedList" | "BTreeMap" | "BTreeSet" => Exact::plain(24, 8),
            "HashMap" | "HashSet" => { let s = some!(of(*args.last()?)); place(&[s, Exact::plain(32, 8).with(0, 8, 1)], Fixed::None) }
            "RandomState" => Exact::plain(16, 8),
            "BuildHasherDefault" => Exact::plain(0, 1),
            "Duration" => TIME,
            "Instant" | "SystemTime" if !windows => TIME,
            "TypeId" => Exact::plain(16, 8),
            "IoError" => address(1),
            "PathBuf" | "OsString" if !windows => place(&[BUFFER, word], Fixed::None),
            "Ordering" => Exact::plain(1, 1).with(0, 1, 253),
            "Infallible" => Exact { never: true, ..Exact::plain(0, 1) },
            "Bound" => { let t = some!(of(args[0])); choose(&[(vec![t], 0), (vec![t], 1), (vec![], 2)], Said::default()) }
            "ControlFlow" => { let t = some!(all(2)); choose(&[(vec![t[1]], 0), (vec![t[0]], 1)], Said::default()) }
            "Cow" => {
                let t = vars.settle(args[0]);
                let owned = match self.kind(t) {
                    Some(Kind::Str | Kind::Slice) => place(&[BUFFER, word], Fixed::None),
                    _ if self.is_unsized(t) => if windows { return None } else { place(&[BUFFER, word], Fixed::None) },
                    _ => some!(of(t)),
                };
                choose(&[(vec![address(words(t))], 0), (vec![owned], 1)], Said::default())
            }
            _ => {
                if name == "NonZero" && args[0] != CHAR { let t = some!(of(args[0])); return Some(Ok(t.with(0, t.size, 1))) }
                let number = |n: &str| Some(match n { "Bool" | "U8" | "I8" => 1, "U16" | "I16" => 2, "U32" | "I32" => 4, "U64" | "I64" | "Usize" | "Isize" => 8, "U128" | "I128" => 16, _ => return None });
                let n = name.strip_prefix("Atomic").and_then(number)?;
                Exact::plain(n, n)
            }
        }))
    }
}
