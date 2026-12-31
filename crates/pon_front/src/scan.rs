//! Finding items quickly: declarations are parsed, bodies are skipped 64 bytes at a time.
use crate::files::{self, Parts};
use crate::item::{self, Attrs, ConstAt, Header, Open, Start};
use crate::lex::{self, Lexer, T};
use crate::marks::{self, Group};
use crate::names::{self, Import};
use crate::families::{Family, Member};
use crate::written::{Around, Bound, FIRST, Few, Scope, TraitRef, bounds, generics, trait_ref, ty, where_clauses};
use crate::modules::{self, BLOCKS, Draft, IN, Modules, PUBLIC, SEP, Space, explain};
use crate::{AssocSig, Body, Fixed, FnSig, ImplSig, Item, MethodSig, Prim, Sig, TraitSig, Type, diag, diag_fix};
use pon_ir::{Diag, Fix};
use std::cell::Cell;
use std::sync::Arc;

pub mod kept;

/// Reuse a scan after an edit inside one function. Both texts must be single
/// files without expansion marks. Take the old items only when no declaration
/// changed and just the returned function needs checking. Otherwise keep the
/// old scan for normal dependency tracking. On failure leave it untouched.
pub fn changed_body(old: &str, new: &str, items: &mut Vec<Item>) -> Option<(Vec<Item>, Option<usize>)> {
    if old.len().max(new.len()) > i32::MAX as usize { return None }
    let (a, b) = (old.as_bytes(), new.as_bytes());
    // Compare long runs of unchanged bytes a slice at a time.
    let mut lo = 0;
    let mut hi = a.len().min(b.len());
    while hi - lo > 64 {
        let mid = lo + (hi - lo) / 2;
        if a[lo..mid] == b[lo..mid] { lo = mid } else { hi = mid }
    }
    let at = (lo..hi).find(|&i| a[i] != b[i])?;
    let index = items.iter().position(|i| matches!(i.sig, Sig::Fn(_)) && i.start as usize <= at && at < i.end as usize)?;
    let item = &items[index];
    let end = item.end as usize;
    let new_end = b.len().checked_sub(a.len().checked_sub(end)?)?;
    if at >= new_end || a[end..] != b[new_end..] { return None }
    // A test-only import and a static can make the scanner search the whole text.
    let Sig::Fn(f) = &item.sig else { return None };
    if f.fixed.is_some() || item.within.is_some() || old.contains("cfg")
        || items.iter().any(|i| matches!(&i.sig, Sig::Const(c) if c.place)) { return None }
    let owner = item.name.rsplit_once("::").map(|(name, _)| name);
    let around = f.generics.as_ref().and_then(|g| g.around.as_ref());
    // Use the ordinary header reader. The first '{' could be in an
    // attribute, a comment or an array length.
    let mut lx = Lexer::new(old, false);
    lx.pos = item.start as usize;
    lx.next();
    let mut attrs = Attrs::default();
    let mut diags = vec![];
    while matches!(lx.tok, T::Hash | T::OuterDoc) {
        if lx.tok == T::OuterDoc { lx.next() }
        else if !item::attribute(&mut lx, &mut diags, &mut attrs) { return None }
    }
    if item::item_start(&mut lx, &mut diags, &mut attrs, &mut 0, owner.is_some(), Some(""))? != Start::Fn { return None }
    let mut header = Header { scope: Scope::inside(owner, around.map(|a| &**a)), ..Header::default() };
    header.scope.gen_.around = around.cloned();
    item::header(&mut lx, &mut diags, &mut header);
    if !diags.is_empty() || lx.tok != T::LBrace || lx.end as usize > at { return None }
    for (src, end) in [(old, end), (new, new_end)] {
        let body = src.get(lx.end as usize..end)?;
        if body.contains("cfg") || body.contains("macro_rules") || !files::asks(body).is_empty() { return None }
    }
    // A quote or comment may hide the closing brace. An item or use
    // inside the body can affect declarations outside it.
    let mut inner = vec![];
    let was = skip_body(a, lx.end as usize, &mut inner);
    if was.0 != Some(end) || !inner.is_empty() { return None }
    let now = skip_body(b, lx.end as usize, &mut inner);
    if now.0 != Some(new_end) || !inner.is_empty() { return None }

    // A later item on the same line must keep its column for its IR to stay valid.
    let later = |i: &Item| i.start as usize >= end;
    if let Some(next) = items.iter().filter(|i| later(i)).map(|i| i.start as usize).min()
        && !a[end..next].contains(&b'\n')
    {
        let column = |s: &[u8]| crate::columns::count(s.rsplit(|&c| c == b'\n').next().unwrap());
        if column(&a[..end]) != column(&b[..new_end]) { return None }
    }
    // Trait and impl blocks include their methods. A stored generic body is
    // part of its signature. In either case keep both scans for the engine.
    let mut single = f.body.is_none();
    for (j, other) in items.iter().enumerate() {
        if j == index || other.end <= item.start || later(other) { continue }
        if other.start >= item.start || other.end <= item.end || !matches!(other.sig, Sig::Trait(_) | Sig::Impl(_)) { return None }
        single = false;
    }
    let mut updated = if single { std::mem::take(items) } else { items.clone() };
    if end != new_end || was.1 != now.1 {
        // Columns and positions inside declarations (including the blocks
        // in the module table) are relative to the item. Only item ranges,
        // keyword lines and the ranges of enclosing functions are absolute.
        let bytes = new_end as i32 - end as i32;
        let lines = now.1 as i32 - was.1 as i32;
        let shift = |p: &mut u32| if *p as usize >= end { *p = p.strict_add_signed(bytes) };
        for i in &mut updated {
            if later(i) { i.line = i.line.strict_add_signed(lines) }
            shift(&mut i.start);
            shift(&mut i.end);
            for (start, end) in i.within.iter_mut().flat_map(|w| w.iter_mut()) {
                shift(start);
                shift(end);
            }
        }
    }
    let changed = &mut updated[index];
    if let Sig::Fn(f) = &mut changed.sig && let Some(body) = &mut f.body {
        *body = Arc::new(Body { text: new[changed.start as usize..new_end].into(), col: changed.col });
    }
    Some((updated, single.then_some(index)))
}

/// Where a skipped body ended, and how many newlines it held.
type Skipped = (Option<usize>, u32);
/// How many modules a program can have.
const MOST_MODULES: usize = 10_000;

/// Where an item seems to begin inside a function, and how many newlines come before it.
pub(crate) type Inner = Vec<(usize, u32)>;

/// Skip to just after the `}` matching an already consumed `{`. Items on the way are added to `inner`: what looks like
/// one and comes first in a line, or after `{`, `}` or `;`.
pub fn skip_body(s: &[u8], pos: usize, inner: &mut Inner) -> Skipped {
    #[cfg(target_arch = "aarch64")]
    return neon::skip(s, pos, inner);
    #[cfg(not(target_arch = "aarch64"))]
    skip_scalar(s, pos, (1, 0), true, inner)
}

/// `fresh`: a statement can begin here.
pub(crate) fn skip_scalar(s: &[u8], mut pos: usize, (mut depth, mut lines): (u32, u32), mut fresh: bool, inner: &mut Inner) -> Skipped {
    while pos < s.len() {
        let c = s[pos];
        if fresh && c > b' ' && begins_item(&s[pos..]) { inner.push((pos, lines)) }
        fresh = matches!(c, b'\n' | b'{' | b'}' | b';') || fresh && c <= b' ';
        match c {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 { return (Some(pos + 1), lines) }
            }
            b'\n' => lines += 1,
            b'"' | b'\'' | b'/' => {
                if let Some((p, n)) = skip_special(s, pos) {
                    pos = p;
                    lines += n;
                    fresh = false;
                    continue;
                }
            }
            _ => {}
        }
        pos += 1;
    }
    (None, lines)
}

/// Does this look like an item, or an attribute that may belong to one?
#[inline(always)]
pub(crate) fn begins_item(s: &[u8]) -> bool {
    // Two letters tell nearly every other statement apart. For each first one, the bits of those that may follow.
    static SECOND: [u32; 256] = {
        let (w, mut t, mut i) = (b"fnstcoenimtrtyusunpumo#[", [0; 256], 0);
        while i < w.len() { t[w[i] as usize] |= 1 << (w[i + 1] & 31); i += 2 }
        t
    };
    matches!(s, [a, b, ..] if SECOND[*a as usize] >> (b & 31) & 1 != 0) && is_word_of_item(s)
}
fn is_word_of_item(s: &[u8]) -> bool {
    let words: &[&[u8]] = match s { [b'f', b'n', ..] => &[b"fn"], [b's', b't', ..] => &[b"struct", b"static"], [b'c', b'o', ..] => &[b"const"], [b'e', b'n', ..] => &[b"enum"],
        [b'i', b'm', ..] => &[b"impl"], [b't', b'r' | b'y', ..] => &[b"trait", b"type"], [b'u', b's', ..] => &[b"use"], [b'u', b'n', b's', ..] => return begins_unsafe(s), [b'p', b'u', ..] => &[b"pub"], [b'm', b'o', ..] => &[b"mod"], [b'#', b'[', ..] => return true, _ => return false };
    words.iter().any(|w| s.starts_with(w) && s.get(w.len()).is_some_and(|&c| c <= b' ' || c == b'<' || c == b'('))
}

#[cold]
#[inline(never)]
fn begins_unsafe(s: &[u8]) -> bool {
    s.strip_prefix(b"unsafe").is_some_and(|r| { let r = r.trim_ascii_start(); r.starts_with(b"fn ") || r.starts_with(b"impl") })
}

/// Skip a comment, string or character literal at `p`: the end and the newlines
/// inside. None if the byte is just an operator or a label.
fn skip_special(s: &[u8], p: usize) -> Option<(usize, u32)> {
    let mut n = 0;
    let mut q = p + 1;
    match s[p] {
        b'/' => match s.get(q)? {
            b'/' => {
                while q < s.len() && s[q] != b'\n' { q += 1 }
            }
            b'*' => {
                q += 1;
                let mut depth = 1;
                while q < s.len() && depth > 0 {
                    match (s[q], s.get(q + 1)) {
                        (b'/', Some(b'*')) => { depth += 1; q += 1 }
                        (b'*', Some(b'/')) => { depth -= 1; q += 1 }
                        (b'\n', _) => n += 1,
                        _ => {}
                    }
                    q += 1;
                }
            }
            _ => return None,
        },
        b'\'' => q = lex::char_literal_end(s, p)?,
        _ => {
            // Is this the start of a raw string: r"", r#""#, br"", cr""?
            let mut i = p;
            while i > 0 && s[i - 1] == b'#' { i -= 1 }
            let hashes = p - i;
            let mut w = i;
            while w > 0 && lex::is_ident(s[w - 1]) { w -= 1 }
            if matches!(&s[w..i], b"r" | b"br" | b"cr") {
                while q < s.len() {
                    if s[q] == b'\n' { n += 1 }
                    q += 1;
                    if s[q - 1] == b'"' && s[q..].iter().take_while(|&&c| c == b'#').take(hashes).count() == hashes {
                        q += hashes;
                        break;
                    }
                }
            } else {
                while q < s.len() {
                    match s[q] {
                        b'"' => { q += 1; break }
                        b'\n' => n += 1,
                        b'\\' => {
                            q += 1;
                            if s.get(q) == Some(&b'\n') { n += 1 }
                        }
                        _ => {}
                    }
                    q += 1;
                }
            }
        }
    }
    Some((q.min(s.len()), n))
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::*;

    /// Bit masks over 64 bytes: (one of `{}"'/`, newline, blank, one of `{};` or newline).
    #[inline(always)]
    fn classify(b: &[u8; 64]) -> (u64, u64, u64, u64) {
        // A byte's class is LOW[low nibble] & HIGH[high nibble]:
        // 1 for `"` `'` `/`, 2 for braces, 4 for newline, 8 for `;`.
        const LOW: [u8; 16] = [0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 4, 10, 0, 2, 0, 1];
        const HIGH: [u8; 16] = [4, 0, 1, 8, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0];
        const BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
        // SAFETY: NEON is always present on aarch64, and every load is within `b`.
        unsafe {
            let (low, high, bits) = (vld1q_u8(LOW.as_ptr()), vld1q_u8(HIGH.as_ptr()), vld1q_u8(BITS.as_ptr()));
            let v = [0, 16, 32, 48].map(|i| vld1q_u8(b.as_ptr().add(i)));
            let class = |i: usize| {
                let v = v[i];
                vandq_u8(vqtbl1q_u8(low, vandq_u8(v, vdupq_n_u8(15))), vqtbl1q_u8(high, vshrq_n_u8::<4>(v)))
            };
            let c = [class(0), class(1), class(2), class(3)];
            let mask = |m: [uint8x16_t; 4]| {
                let m = m.map(|m| vandq_u8(m, bits));
                let c = vpaddq_u8(vpaddq_u8(m[0], m[1]), vpaddq_u8(m[2], m[3]));
                vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(c, c)))
            };
            (mask(c.map(|c| vtstq_u8(c, vdupq_n_u8(3)))), mask(c.map(|c| vtstq_u8(c, vdupq_n_u8(4)))), mask(v.map(|v| vcleq_u8(v, vdupq_n_u8(b' ')))), mask(c.map(|c| vtstq_u8(c, vdupq_n_u8(14)))))
        }
    }

    pub fn skip(s: &[u8], mut pos: usize, inner: &mut super::Inner) -> super::Skipped {
        let (mut depth, mut lines) = (1u32, 0u32);
        // 1 if a statement can begin here.
        let mut fresh = 1;
        'chunk: while let Some(b) = s.get(pos..).and_then(|r| r.first_chunk::<64>()) {
            let (special, newlines, blank, ends) = classify(b);
            // The first byte after each end that is not blank: a carry runs over those that are.
            let (sum, over) = (ends << 1 | fresh).overflowing_add(blank & !newlines);
            let first = sum & !blank;
            let mut special = special | first;
            while special != 0 {
                let i = special.trailing_zeros() as usize;
                special &= special - 1;
                if first >> i & 1 != 0 && super::begins_item(&s[pos + i..]) { inner.push((pos + i, lines + (newlines & ((1 << i) - 1)).count_ones())) }
                match b[i] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return (Some(pos + i + 1), lines + (newlines & ((1 << i) - 1)).count_ones());
                        }
                    }
                    b'"' | b'\'' | b'/' => if let Some((p, n)) = super::skip_special(s, pos + i) {
                        fresh = 0;
                        lines += (newlines & ((1 << i) - 1)).count_ones() + n;
                        pos = p;
                        continue 'chunk;
                    },
                    _ => {}
                }
            }
            lines += newlines.count_ones();
            fresh = over as u64 | ends >> 63;
            pos += 64;
        }
        super::skip_scalar(s, pos, (depth, lines), fresh != 0, inner)
    }
}

/// Open-addressing set of item indexes, to find duplicate names.
struct Names { slots: Vec<u32>, mask: usize }
impl Names {
    fn new(n: usize) -> Self {
        let cap = (n * 2).next_power_of_two().max(16);
        Names { slots: vec![0; cap], mask: cap - 1 }
    }
    /// Returns an earlier item with the same name, or records this one.
    fn insert(&mut self, items: &[Item], name: &[u8], hash: u32) -> Option<usize> {
        if (items.len() + 1) * 4 > self.slots.len() * 3 {
            let mut bigger = Names::new(self.slots.len());
            for (i, it) in items.iter().enumerate() {
                let mut h = lex::hash(it.name.as_bytes()) as usize & bigger.mask;
                while bigger.slots[h] != 0 { h = (h + 1) & bigger.mask }
                bigger.slots[h] = i as u32 + 1;
            }
            *self = bigger;
        }
        let free = match self.find(items, name, hash) { Ok(i) => return Some(i), Err(free) => free };
        self.slots[free] = items.len() as u32 + 1;
        None
    }
    /// The item with this name, or the slot where it would go.
    fn find(&self, items: &[Item], name: &[u8], hash: u32) -> Result<usize, usize> {
        let mut h = hash as usize & self.mask;
        while self.slots[h] != 0 {
            let i = self.slots[h] as usize - 1;
            if items[i].name.as_bytes() == name { return Ok(i) }
            h = (h + 1) & self.mask;
        }
        Err(h)
    }
}

struct Scanner<'a> {
    src: &'a str,
    /// Where the body of the last function begins.
    body: u32,
    lx: Lexer<'a>,
    items: Vec<Item>,
    names: Names,
    diags: Vec<Diag>,
    /// Which of them only hold if the types in the names of blocks are those of the file itself, not of its modules.
    early: Vec<usize>,
    /// Is this being read only for tests? Where all that is stands, and where the one that is being read begins.
    testing: bool,
    tested: Vec<(u32, u32)>,
    tested_from: Option<u32>,
    /// Names that only tests know.
    only: Vec<((u32, u32), Only)>,
    /// Items outside of functions that stand just so in a block too: the number, and that block.
    again: Vec<(u32, (u32, u32))>,
    /// Types with an `impl` block: where it names them, how many lifetimes and types it gives, and `testing`.
    impls: Vec<((u32, u32), [usize; 2], String, bool)>,
    /// What the current block has besides items.
    methods: Vec<MethodSig>,
    assoc: Vec<(Box<str>, Associated)>,
    /// What `use` asks for, with the place and line of the item, `within` and `testing`.
    imports: Vec<(Import, (u32, u32), u32, Option<(u32, u32)>, bool)>,
    /// The function whose inner items are being read.
    within: Option<(u32, u32)>,
    /// In how many functions this one stands.
    nest: u32,
    /// What may be items in the function that was read last.
    inner: Inner,
    /// Type parameters of functions with items in them, which hide the names of other types there.
    hiding: Vec<(Box<str>, (u32, u32))>,
    /// The library may add functions to any type.
    library: bool,
    /// The modules that were found so far, of which the first is the file, and the one that is being read.
    draft: Draft,
    home: u16,
    /// The block in a function that is being read, and how many blocks there were before the function; see `modules`.
    /// `stands`: the items in blocks, with those.
    block: Option<u16>,
    stands: Vec<(String, u16)>,
    /// Items that others are the same as, and where those stand.
    also: Vec<(usize, u16)>,
    /// Of each block the function, its number there, and where it begins behind the beginning of that.
    blocks: Vec<(String, u32, u32)>,
    /// What stands in blocks besides items, which only matters in a file with modules.
    late: Vec<(Lexer<'a>, u16, bool)>,
    /// Is there a function that has items and a `use` in it? What they mean only the table of modules can tell.
    mixed: bool,
    /// Is each `use` in a function looked at, or was one passed over?
    all: bool,
    passed: bool,
    /// Does each item in a block have a name of its own, see `modules::BLOCK`? If not, `clashes` says whether it must. `marks`:
    /// what stands before the names in each block then, and `marked`: how many of them begin like this.
    apart: bool,
    clashes: &'a Cell<bool>,
    /// The aliases that have an `impl` block, which is one for what they stand for.
    aliases: &'a Aliases,
    marks: Vec<String>,
    marked: std::collections::HashMap<String, u32>,
    /// What the attributes before the current item and those around it allow.
    allows: u16,
    /// What the names in the file mean, when that is known.
    mods: Option<&'a Modules>,
    /// Is this one of several files? All numbers of modules and blocks are those in this file then; see `kept`.
    file: Option<kept::Around<'a>>,
    /// The files that it asks for.
    children: Vec<kept::Child>,
    /// Where the name of each item stands, for several files.
    named_at: Vec<(u32, u32)>,
    /// Does a `}` end the module that is being read? Not if it is a whole file.
    closes: bool,
    /// From where each of the items can be seen, and from where the next one can.
    seen: Vec<u16>,
    open: u16,
    /// The latter as in `FieldSig`.
    level: u8,
    homes: Vec<(Box<str>, u16)>,
    hidden: Vec<(Box<str>, u16)>,
    /// The groups around, which calls of macros became.
    calls: Vec<Group>,
}
/// What only tests know: what a `use` brings, a module with its number, or one in a file of its own with its place in `children`.
#[derive(Clone, Copy)]
enum Only { Use, Module(u16), File(usize) }
/// `type Name: Bounds;` or `type Name = Type;` in a block.
enum Associated { Bounds(AssocSig), Is(Type), Own(Family, Type) }
#[derive(Clone, Copy, PartialEq)]
enum Block { Own, Trait, Impl }
/// The block that an item stands in, named as in the names of its items.
#[derive(Clone, Copy)]
struct Owner<'o> { name: &'o str, around: Option<&'o Arc<Around>>, block: Block }

/// Aliases with their names.
type Aliases = std::cell::RefCell<Vec<(String, crate::AliasSig)>>;

pub fn scan(src: &str, library: bool) -> Result<Vec<Item>, Vec<Diag>> { scan_made(src, library, false) }
/// `made`: this is what macros made, with marks in it.
pub fn scan_made(src: &str, library: bool, made: bool) -> Result<Vec<Item>, Vec<Diag>> {
    let (clashes, aliases) = (Cell::new(false), Aliases::default());
    let clashes = (&clashes, &aliases);
    let mut first = read(src, (library, made), None, false, clashes, false);
    let apart = clashes.0.get();
    if apart { first = read(src, (library, made), None, true, clashes, true) }
    let mut s = first?;
    if !s.has_table() { crate::defaults::fill_items(&mut s.items, src)?; return Ok(s.items) }
    let mut diags = vec![];
    let mods = std::mem::take(&mut s.draft).build(&mut s.items.iter().map(|i| (i, 0)), src, &mut diags);
    if !diags.is_empty() { return Err(explain(diags)) }
    modules::ASKED.with_borrow_mut(Vec::clear);
    let mut s = read(src, (library, made), Some(&mods), true, clashes, apart).map_err(explain)?;
    let more = More { homes: std::mem::take(&mut s.homes), hidden: std::mem::take(&mut s.hidden), inside: std::mem::take(&mut s.stands), blocks: std::mem::take(&mut s.blocks), asked: modules::ASKED.take() };
    let mut items = std::mem::take(&mut s.items);
    let mods = more.add_to(mods, &mut items)?;
    items.push(table_item(Arc::new(mods)));
    crate::defaults::fill_items(&mut items, src)?;
    Ok(items)
}
fn table_item(mods: Arc<Modules>) -> Item { Item { name: modules::ITEM.into(), sig: Sig::Modules(mods), start: 0, end: 0, line: 1, col: 0, is_test: false, expects: Default::default(), testing: false, within: None, allows: 0 } }
/// What only the second reading tells the table; see `Modules`, and for the last three `Scanner`.
#[derive(Default)]
struct More { homes: Vec<(Box<str>, u16)>, hidden: Vec<(Box<str>, u16)>, inside: Vec<(String, u16)>, blocks: Vec<(String, u32, u32)>, asked: Vec<(u16, Box<str>, (u32, u32))> }
impl More {
    fn add_to(self, mut mods: Modules, items: &mut [Item]) -> Result<Modules, Vec<Diag>> {
        let More { mut homes, mut hidden, mut inside, blocks, mut asked } = self;
        homes.sort_unstable();
        hidden.sort_unstable();
        let base = mods.blocks as usize;
        for (block, (name, number, at)) in mods.list[base..].iter_mut().zip(&blocks) { (block.path, block.at) = (format!("{name}#{number}").into(), *at) }
        if !blocks.is_empty() { mods.sort() }
        inside.sort_unstable();
        inside.dedup_by(|a, b| a.0 == b.0);
        mods.inside = inside.into_iter().map(|(name, block)| (name.into(), block - BLOCKS + mods.blocks)).collect();
        // What a type hides, it hides under its other names too.
        if !hidden.is_empty() {
            let mut of: std::collections::HashMap<&str, &str> = items.iter().filter_map(|i| if let Sig::Alias(a) = &i.sig { Some((&*i.name, modules::name_in(&a.ty)?)) } else { None }).collect();
            let mut more: Vec<(Box<str>, u16)> = vec![];
            for i in items.iter().filter(|i| matches!(i.sig, Sig::Alias(_))) {
                // To the end of the chain, and from then on all in it lead there at once. One that leads back to itself ends somewhere.
                let mut end = &*i.name;
                for _ in 0..of.len() { match of.get(end) { Some(n) => end = n, None => break } }
                let mut at = &*i.name;
                while at != end && let Some(n) = of.get_mut(at) { at = std::mem::replace(n, end) }
                of.remove(end);
                let from = format!("{end}::");
                more.extend(hidden[hidden.partition_point(|h| *h.0 < *from)..].iter().map_while(|h| Some((format!("{}::{}", i.name, h.0.strip_prefix(&*from)?).into(), h.1))));
            }
            hidden.extend(more);
            hidden.sort_unstable();
            hidden.dedup();
        }
        // The table says it better.
        for i in items { i.within = None }
        (mods.homes, mods.hidden, mods.whole) = (homes, hidden, true);
        // Lengths in the declarations asked for something that may be private.
        asked.retain(|a| mods.hides(a.0, &a.1));
        asked.sort_unstable_by_key(|a| a.2);
        asked.dedup_by_key(|a| a.2);
        if !asked.is_empty() { return Err(asked.iter().map(|a| modules::private(crate::written::last(&a.1), a.2)).collect()) }
        Ok(mods)
    }
}
/// Read the file. `mods`: what is known of its modules. `all`: look at each `use` in a function too, which only a table needs.
/// The last two are as in `Scanner`.
fn read<'a>(src: &'a str, (library, made): (bool, bool), mods: Option<&'a Modules>, all: bool, clashes: (&'a Cell<bool>, &'a Aliases), apart: bool) -> Result<Scanner<'a>, Vec<Diag>> {
    if src.len() > i32::MAX as usize {
        return Err(vec![diag("file-too-large", 0, 0, "files over 2 GB are not supported".into())]);
    }
    let mut s = Scanner::new(src, (library, made), mods, all, clashes, apart);
    s.draft.modules.push((String::new(), 0, PUBLIC, String::new()));
    s.items(None, false);
    if s.passed && s.has_table() { return read(src, (library, made), mods, true, clashes, apart) }
    // See `macros::expand_file`.
    if !library && !made && let Some(i) = s.items.iter().find(|i| i.name.len() > 17 && i.name.contains("__pon_tls_")) {
        s.diags.push(diag("unsupported", i.start, i.start + 1, "reserved thread-local implementation name".into()));
    }
    // Each function has its own copy of the tables that it uses, so an address tells which function it is.
    if let Some(i) = s.items.iter().find(|i| matches!(&i.sig, Sig::Const(c) if c.place)) && src.contains("ptr::eq") {
        s.diags.push(no_address(i.start));
    }
    if !s.only.is_empty() && mods.is_none() { s.known_to_tests() }
    if mods.is_none() && !s.mixed && s.draft.modules.len() == 1 {
        // The types know `Result` with two arguments themselves, unless the table says that it is another name here.
        s.mixed = !s.imports.is_empty() && (s.splits() || s.imports.iter().any(|i| *i.0.name == *"Result" && (*i.0.path != *"std::io::Result" || names_result_oddly(src))))
            || !library && s.names.find(&s.items, b"Result", lex::hash(b"Result")).is_ok_and(|i| !takes_one(&s.items[i].sig) || names_result_oddly(src));
    }
    if s.passed && s.has_table() { return read(src, (library, made), mods, true, clashes, apart) }
    if mods.is_none() && s.has_table() {
        if s.draft.modules.len() == 1 { s.keep_names() }
        // The second reading finds out.
        for i in s.early.drain(..).rev() { s.diags.remove(i); }
        return if s.diags.is_empty() { Ok(s) } else { Err(explain(s.diags)) }
    }
    if s.diags.is_empty() && mods.is_none() { s.bring_in() }
    if s.look_at_all() { return read(src, (library, made), mods, all, clashes, apart) }
    if s.diags.is_empty() { Ok(s) } else { Err(s.diags) }
}
/// `at`: where a `static` begins.
fn no_address(at: u32) -> Diag { diag("unsupported", at, at + 6, "a `static` is not supported in a program that compares addresses with `ptr::eq`; use a local variable or compare values instead".into()) }

/// An error if a `use` only for tests brings `name`, and others write that too.
fn brought_for_tests(name: &str, at: (u32, u32), others: impl FnOnce() -> bool) -> Option<Diag> {
    if name == "*" { return Some(diag("unsupported", at.0, at.1, "`#[cfg(test)]` is not supported before a `use` with `*`; put it into the module of the tests".into())) }
    others().then(|| diag("unsupported", at.0, at.1, format!("`{name}` is brought in only for tests, and stands elsewhere too; put this `use` into the module of the tests")))
}
/// Does `name` stand in the file outside of `tested`? One of a module matters only before or after `::`, and in a `use`.
fn stands_elsewhere(src: &str, tested: &[(u32, u32)], name: &str, module: bool) -> bool {
    if !src.contains(name) { return false }
    let outside = |at: u32| tested.partition_point(|t| t.0 <= at).checked_sub(1).is_none_or(|i| tested[i].1 <= at);
    let word = |c: Option<char>| c.is_some_and(|c| c == '_' || c.is_alphanumeric());
    // Text has names in it, as in `"{NAME}"` or `"{:>NAME$}"`.
    let printed = |start: usize, text: &str| text.match_indices(name).any(|(i, _)| {
        let (before, after) = (text[..i].chars().next_back(), text[i + name.len()..].trim_start());
        outside((start + i) as u32) && !word(before) && (after.starts_with(['}', '$']) || after.starts_with(':') && text[..i].trim_end().ends_with('{'))
    });
    let mut lx = files::begin(src, 0, true);
    let (mut before, mut in_use) = (T::Eof, false);
    loop {
        let (tok, start, end) = (lx.tok, lx.start as usize, lx.end as usize);
        if matches!(tok, T::Eof | T::Bad) { return tok == T::Bad }
        in_use = &src[start..end] == "use" || in_use && tok != T::Semi;
        lx.next();
        let is = |tok: T| if module { in_use || before == T::PathSep || lx.tok == T::PathSep } else { before != T::Dot && tok != T::Str };
        if &src[start..end] == name && outside(start as u32) && is(tok) || !module && tok == T::Str && printed(start, &src[start..end]) { return true }
        before = tok;
    }
}

impl<'a> Scanner<'a> {
    fn new(src: &'a str, (library, made): (bool, bool), mods: Option<&'a Modules>, all: bool, (clashes, aliases): (&'a Cell<bool>, &'a Aliases), apart: bool) -> Self {
        let n = src.len() / 256 + 4;
        Scanner { src, body: 0, lx: files::begin(src, 0, made), items: Vec::with_capacity(n), names: Names::new(n), diags: vec![], early: vec![], testing: false, tested: vec![], tested_from: None, only: vec![], again: vec![], impls: vec![], methods: vec![], assoc: vec![], imports: vec![], within: None, nest: 0, inner: vec![], hiding: vec![], library, draft: Draft::default(), home: 0, block: None, stands: vec![], also: vec![], blocks: vec![], late: vec![], mixed: apart, all, passed: false, apart, clashes, aliases, marks: vec![], marked: Default::default(), allows: 0, mods, seen: vec![], open: PUBLIC, level: crate::OPEN, homes: vec![], hidden: vec![], file: None, children: vec![], named_at: vec![], closes: false, calls: vec![] }
    }
    /// What only all items together can tell. True if the file must be read again, with the `aliases` that are known now.
    fn look_at_all(&mut self) -> bool {
        if self.diags.is_empty() && self.check_impls() && self.diags.is_empty() { return true }
        if self.diags.is_empty() {
            let none = Modules { list: vec![Default::default()], ..Modules::default() };
            let (names, items, seen) = (&self.names, &self.items, &self.seen);
            self.diags = self.mods.unwrap_or(&none).exposed(items, seen, |n| names.find(items, n.as_bytes(), lex::hash(n.as_bytes())).map_or(PUBLIC, |i| seen[i]));
        }
        for (name, at) in std::mem::take(&mut self.hiding) {
            if self.names.find(&self.items, name.as_bytes(), lex::hash(name.as_bytes())).is_ok() {
                self.diags.push(diag("unsupported", at.0, at.0 + 1, format!("this function has items in it, and its type parameter `{name}` is also the name of something else; use different names")));
            }
        }
        false
    }
    /// The modules, and the one that is being read.
    fn at(&self) -> Option<(&'a Modules, u16)> {
        let (base, before) = self.file.as_ref().map_or((0, 0), |f| (f.base, f.before));
        self.mods.map(|m| (m, self.block.map_or(self.home + base, |b| b - BLOCKS + m.blocks + before)))
    }
    /// Is it the module around all others?
    fn is_root(&self) -> bool { self.home == 0 && self.file.as_ref().is_none_or(|f| f.is_first()) }
    /// The number of the module so many further out than this.
    fn further_out(&self, by: u8) -> u16 {
        let (mut at, mut left) = (self.home, by);
        while left > 0 && at != 0 {
            (at, left) = (self.draft.modules[at as usize].1, left - 1);
            while at >= BLOCKS { at = self.draft.blocks[(at - BLOCKS) as usize] }
        }
        match &self.file { Some(f) if left > 0 && f.depth() > 0 => kept::ROOT - f.depth().saturating_sub(left as u16), _ => at }
    }
    /// Is a module around it, or are there others, so that names need more than themselves?
    fn is_split(&self) -> bool { self.draft.modules.len() > 1 || self.file.is_some() }
    /// Does it take a table to say what the names mean? Without modules, all of them can stand together unless one is that of a
    /// type and of a value.
    fn has_table(&self) -> bool { self.draft.modules.len() > 1 || self.mixed }
    /// Two that one name can be without a table: is `sig` something of this space?
    fn is_in(sig: &Sig, space: Space) -> bool {
        match sig { Sig::Fn(_) | Sig::Const(_) => space == Space::Value, Sig::Struct(s) if s.variants.is_none() && s.form != crate::Form::Named => true, _ => space == Space::Type }
    }
    /// Does a `use` bring a name that something else has in the other space? Or does it pass something on, which must be public then?
    fn splits(&self) -> bool {
        if self.draft.imports.iter().any(|b| b.seen == PUBLIC && !b.is.name.is_empty() && !b.is.path.starts_with("std")) { return true }
        let mut seen: std::collections::HashMap<&str, &str> = std::collections::HashMap::with_capacity(self.imports.len());
        self.imports.iter().map(|i| &i.0).filter(|i| !matches!(&*i.name, "" | "_" | names::NOTHING)).any(|i| {
            let spaces = names::spaces;
            let library = i.path.starts_with("std::");
            // The table knows what is there without any `use`.
            if !library && names::everywhere(i.path.split("::").next().unwrap_or("")).is_some() { return true }
            // Nor is there an item for a name that is another import.
            if !i.path.contains("::") && self.names.find(&self.items, i.path.as_bytes(), lex::hash(i.path.as_bytes())).is_err() { return true }
            if let Some(other) = seen.insert(&i.name, &i.path) && *other != *i.path && library && other.starts_with("std::") && spaces(other) != spaces(&i.path) { return true }
            self.names.find(&self.items, i.name.as_bytes(), lex::hash(i.name.as_bytes())).is_ok_and(|k| !library || spaces(&i.path) != modules::SPACES.map(|s| Self::is_in(&self.items[k].sig, s)))
        })
    }
    /// So far there was no need to keep the names.
    fn keep_names(&mut self) {
        let mut stands = self.stands.iter();
        let mut next = stands.next();
        for (i, seen) in self.items.iter().zip(&self.seen) {
            // Both lists are in the same order.
            let block = if next.is_some_and(|n| n.0 == i.name) { let b = next.map(|n| n.1); next = stands.next(); b } else { None };
            if i.name.contains(':') || i.name.starts_with('<') { continue }
            let short = if i.name.starts_with("_#") { "_" } else { modules::short(&i.name) };
            self.draft.items.push(modules::Own::new(block.unwrap_or(0), short, &i.name, &i.sig, *seen, if matches!(&i.sig, Sig::Struct(s) if s.is_closed()) { 0 } else { *seen }));
        }
        for (i, home) in std::mem::take(&mut self.also) {
            let i = &self.items[i];
            if i.name.contains(':') { continue }
            self.draft.items.push(modules::Own::new(home, &i.name, &i.name, &i.sig, 0, 0));
        }
        let (lx, block, testing, open) = (self.lx.clone(), self.block, self.testing, self.open);
        for (at, block, testing) in std::mem::take(&mut self.late) {
            (self.lx, self.block, self.testing) = (at, Some(block), testing);
            self.items(None, true);
        }
        (self.lx, self.block, self.testing, self.open) = (lx, block, testing, open);
    }
    /// The whole name of an item of this module.
    fn whole(&self, name: &str) -> String {
        if self.apart && let Some(b) = self.block { return format!("{}{SEP}{name}", self.marks[(b - BLOCKS) as usize]) }
        if self.is_root() { name.into() } else { format!("{}{SEP}{name}", self.draft.modules[self.home as usize].0) }
    }

    /// The rest of `mod name { .. }`. False after an error.
    fn module(&mut self, testing: bool) -> bool {
        // Now it takes a table, for which all is read again.
        if self.passed { self.mixed = true; self.lx.stop(); return true }
        let lx = &mut self.lx;
        if lx.tok != T::Ident { self.diags.push(item::unexpected(lx, "the name of the module")); return false }
        let (at, name) = ((lx.start, lx.end), &self.src[lx.start as usize..lx.end as usize]);
        lx.next();
        let ends = lx.tok == T::Semi;
        if ends && let Some(why) = self.file.as_ref().and_then(|f| f.lacks(at.0)) { self.diags.push(why.clone()); lx.next(); return true }
        if ends && !self.file.as_ref().is_some_and(|f| f.asked.binary_search(&at.0).is_ok()) { self.diags.push(diag("unsupported", at.0, at.1, "a module in a file of its own is not supported here; put what is in it here, between `{` and `}`".into())); return false }
        if !ends && lx.tok != T::LBrace { self.diags.push(item::unexpected(lx, "`{`")); return false }
        let open = lx.start;
        lx.next();
        // In a function, only its block knows this name.
        if self.within.is_some() { self.clashes.set(true) }
        let (path, up, block) = (self.whole(name), self.home, self.block);
        if path.split(SEP).count() > 100 { self.diags.push(diag("too-deep", at.0, at.1, "these modules are nested too deeply".into())); return false }
        if !self.draft.known.insert(path.clone()) { self.diags.push(diag("duplicate-name", at.0, at.1, format!("`{name}` is defined more than once"))) }
        if matches!(name, "std" | "core") || item::prim(name.as_bytes()).is_some() { self.diags.push(diag("reserved-name", at.0, at.1, "a module cannot have this name".into())) }
        // The file itself is the first one.
        if self.draft.modules.len() > MOST_MODULES { self.diags.push(diag("too-large", at.0, at.1, format!("a program cannot have more than {MOST_MODULES} modules"))); return false }
        if ends {
            if testing { self.only.push((at, Only::File(self.children.len()))) }
            self.children.push(kept::Child { at: at.0, path, up, seen: self.open, name: name.into(), testing: self.testing, allows: self.allows });
            return true;
        }
        let lx = &mut self.lx;
        while lx.tok == T::InnerDoc { lx.next() }
        if !self.is_split() && self.mods.is_none() { self.keep_names() }
        self.home = self.draft.modules.len() as u16;
        if testing { self.only.push((at, Only::Module(self.home))) }
        self.draft.modules.push((path, block.unwrap_or(up), self.open, name.into()));
        let closes = std::mem::replace(&mut self.closes, true);
        let before = self.diags.len();
        self.block = None;
        self.items(None, false);
        self.closes = closes;
        if self.lx.tok == T::Eof {
            // After an error in it, the end may only have been missed.
            if self.diags.len() == before { self.diags.push(why_unclosed(self.lx.src, open)) }
        } else if self.lx.tok == T::RBrace { self.lx.next() }
        (self.home, self.block) = (up, block);
        true
    }

    /// Read items to the end of the file or, in the `impl` block of `owner`, to
    /// its `}`; or just `one`. False if an error left the lexer outside of that block.
    fn items(&mut self, owner: Option<Owner>, one: bool) -> bool {
        let (testing, allows) = (self.testing, self.allows);
        let fine = self.items_in(owner, one, testing, allows);
        (self.testing, self.allows) = (testing, allows);
        self.after_test();
        fine
    }
    /// Remember where an item for tests stood, if one was just read.
    fn after_test(&mut self) { if !self.testing && let Some(from) = self.tested_from.take() { self.tested.push((from, self.lx.prev_end)) } }
    /// `testing`: whether something around them is only for tests. `allows`: what is allowed there.
    fn items_in(&mut self, owner: Option<Owner>, one: bool, testing: bool, allows: u16) -> bool {
        // A doc comment or attribute still waiting for its item.
        let mut waiting: Option<(u32, u32)> = None;
        let mut left = if one { 1 } else { usize::MAX };
        let mut around = Attrs { allows, ..Attrs::default() };
        while !one && (self.lx.tok == T::InnerDoc || self.lx.tok == T::Hash && item::inner_attribute(&mut self.lx, &mut around)) { if self.lx.tok == T::InnerDoc { self.lx.next() } }
        let allows = around.allows;
        while self.diags.len() < crate::MAX_DIAGS && left > 0 {
            left -= 1;
            self.testing = testing;
            self.after_test();
            if matches!(self.lx.tok, T::Open | T::Close) && !self.of_macros() { return true }
            while self.lx.tok == T::OuterDoc {
                waiting = Some((self.lx.start, self.lx.end));
                self.lx.next();
            }
            let start = self.lx.start;
            let mut attrs = Attrs { allows, ..Attrs::default() };
            let mut bad_attr = false;
            while matches!(self.lx.tok, T::Hash | T::OuterDoc) {
                waiting = Some((self.lx.start, self.lx.end));
                if self.lx.tok == T::OuterDoc { self.lx.next(); continue }
                bad_attr |= !item::attribute(&mut self.lx, &mut self.diags, &mut attrs);
            }
            if self.lx.tok == T::Eof || (owner.is_some() || self.closes) && self.lx.tok == T::RBrace {
                if let (Some((s, e)), false) = (waiting, bad_attr) {
                    self.diags.push(diag("expected-item", s, e, "expected an item after this".into()));
                }
                return true;
            }
            waiting = None;
            self.allows = attrs.allows;
            if self.lx.tok == T::Pub && owner.is_some_and(|o| o.block != Block::Own) {
                let (start, end) = (self.lx.start, self.lx.end);
                let fix = Fix { description: "remove it".into(), start, end, replacement: String::new() };
                self.diags.push(diag_fix("syntax", start, end, "what a trait has is as public as the trait, so there is no `pub` here".into(), Some(fix)));
            }
            let before = self.diags.len();
            let mut line = 0;
            let Some(kind) = item::item_start(&mut self.lx, &mut self.diags, &mut attrs, &mut line, owner.is_some(), Some(&self.draft.modules[self.home as usize].0)) else {
                if owner.is_some() { self.recover(); return false }
                recover_item(&mut self.lx);
                continue;
            };
            self.open = match attrs.open {
                Open::No => self.home,
                Open::All => PUBLIC,
                Open::File => if self.file.as_ref().is_none_or(|f| f.is_first()) { 0 } else { kept::ROOT },
                Open::Up(n) => self.further_out(n),
            };
            self.level = attrs.open.up();
            if (attrs.testing || attrs.test) && !testing {
                (self.testing, self.tested_from) = (true, Some(start));
                if owner.is_some_and(|o| o.block != Block::Own) { self.diags.push(diag("unsupported", start, start + 1, "`#[cfg(test)]` is not supported inside of traits and their `impl` blocks; put it before the whole block".into())) }
            }
            // rustc only warns before a constant of a type or trait.
            let bare = kind == Start::Const && owner.is_some();
            if !matches!(kind, Start::Fn | Start::ConstFn) && (attrs.test || attrs.inline && !bare) {
                self.diags.push(diag("bad-attribute", start, start + 1, "`#[test]` and `#[inline]` belong on functions".into()));
            }
            if attrs.tracked && !matches!(kind, Start::Fn | Start::ConstFn) {
                self.diags.push(diag("bad-attribute", start, start + 1, "`#[track_caller]` belongs on functions".into()));
            }
            if let (false, Some((s, e))) = (matches!(kind, Start::Struct | Start::Enum), attrs.derive) {
                self.diags.push(diag("bad-attribute", s, e, "only structs and enums can derive traits".into()));
            }
            if let (false, Some((s, e))) = (matches!(kind, Start::Struct | Start::Enum), attrs.repr.at) {
                self.diags.push(diag("bad-attribute", s, e, "`#[repr(..)]` belongs on structs and enums".into()));
            }
            if let (false, Some((s, e))) = (matches!(kind, Start::Struct | Start::Enum), attrs.unfinished) {
                self.diags.push(diag("bad-attribute", s, e, "`#[non_exhaustive]` belongs on structs and enums".into()));
            }
            if attrs.deprecated && (kind == Start::Impl || owner.is_some_and(|o| o.block == Block::Impl)) {
                self.diags.push(diag("unsupported", start, start + 1, "`#[deprecated]` is not supported on `impl` blocks, nor on what is in one for a trait; leave it out or put it on the type".into()));
            }
            let found = match kind {
                Start::Fn | Start::ConstFn => {
                    let Some((at, hash, mut sig, open)) = self.function(owner, attrs, before) else {
                        self.recover();
                        if owner.is_some() { return false }
                        continue;
                    };
                    let text = &self.src[at.0 as usize..at.1 as usize];
                    sig.danger = attrs.danger;
                    if attrs.danger && owner.is_some_and(|o| o.block != Block::Own) { self.diags.push(diag("unsupported", at.0, at.1, "`unsafe fn` is not supported in traits; put it in an `impl` block of its own".into())) }
                    if attrs.danger && owner.is_none() && (text == "main" || attrs.test) { self.diags.push(diag("bad-main", at.0, at.1, format!("`{text}` cannot be `unsafe`"))) }
                    if attrs.tracked {
                        sig.tracked = true;
                        if owner.is_some_and(|o| o.block != Block::Own) || attrs.test {
                            self.diags.push(diag("unsupported", at.0, at.1, "`#[track_caller]` is not supported on tests and on functions of traits; leave it out, or put it on a function that this one calls".into()));
                        } else if owner.is_none() && self.home == 0 && text == "main" {
                            self.diags.push(diag("bad-main", at.0, at.1, "`main` cannot have `#[track_caller]`; nobody calls it".into()));
                        }
                    }
                    if kind == Start::ConstFn {
                        if owner.is_some_and(|o| o.block != Block::Own) || attrs.test || text == "main" { self.diags.push(diag("syntax", at.0, at.1, "functions of traits, tests and `main` cannot be `const`".into())) }
                        sig.fixed = Some(Arc::new(Fixed { text: self.src[start as usize..self.lx.prev_end as usize].into(), constant: false }));
                    }
                    if owner.is_some_and(|o| o.block != Block::Own) { self.methods.push(MethodSig { name: text.into(), sig: sig.clone(), default: open }) }
                    Some((at, hash, Sig::Fn(sig)))
                }
                Start::Struct | Start::Enum => {
                    let (mut name, mods, before) = ((0, 0), self.at(), if self.mods.is_some() { self.whole("") } else { String::new() });
                    item::struct_decl(&mut self.lx, &mut self.diags, kind == Start::Enum, &attrs, mods, &before, Some(&self.draft.modules[self.home as usize].0), &mut name, &mut vec![]).map(|mut s| {
                        if let Some((nl, col)) = attrs.clone_at { s.clone_at = (line.saturating_sub(nl + 1), col) }
                        (name, 0, Sig::Struct(s))
                    })
                }
                // With type parameters around it, its value may be another one for each type, and with lifetimes its type. And others than `B<f64>` do
                // not have what stands in `impl B<f64>`.
                Start::Const if let Some(o) = owner && (o.block != Block::Own || o.around.is_some_and(|a| !a.gen_.types.is_empty() || !a.gen_.lives.is_empty() || matches!(&a.this, Type::Of(o) if !o.args.is_empty()))) => {
                    let mut h = Header { scope: Scope { mods: self.at(), ..Scope::inside(Some(o.name), o.around.map(|a| &**a)) }, may_end: o.block == Block::Trait, ..Header::default() };
                    h.scope.gen_.around = o.around.cloned();
                    item::const_header(&mut self.lx, &mut self.diags, &mut h);
                    if self.diags.len() > before { self.recover(); return false }
                    let given = self.lx.tok == T::Eq;
                    self.lx.next();
                    if given && item::const_value(&mut self.lx, &mut self.diags).is_none() { self.recover(); return false }
                    let mut sig = h.sig();
                    sig.fixed = Some(Arc::new(Fixed { text: self.src[start as usize..self.lx.prev_end as usize].into(), constant: true }));
                    if o.block != Block::Own { self.methods.push(MethodSig { name: self.src[h.name.0 as usize..h.name.1 as usize].into(), sig: sig.clone(), default: given }) }
                    Some((h.name, h.hash, Sig::Fn(sig)))
                }
                Start::Const | Start::Static => {
                    let mut at = ConstAt::default();
                    let mut scope = Scope { mods: self.at(), ..Scope::inside(owner.map(|o| o.name), owner.and_then(|o| o.around).map(|a| &**a)) };
                    item::const_decl(&mut self.lx, &mut self.diags, &mut scope, &mut at, kind == Start::Static).map(|c| (at.name, at.hash, Sig::Const(c)))
                }
                Start::Impl | Start::Trait => {
                    let fine = if kind == Start::Impl { self.impl_block(start, line, attrs.danger) } else { self.trait_block(start, line) };
                    if fine { continue }
                    None
                }
                Start::Mod => { if !self.module(attrs.testing && !testing) { self.recover() } continue }
                Start::Use => match names::import(&mut self.lx, &mut self.diags) {
                    Some(list) => {
                        if attrs.testing && !testing { for i in &list { self.only.push((i.at, Only::Use)) } }
                        // Those of the library are never known by other names there.
                        self.draft.imports.extend(list.iter().map(|i| modules::Brought { home: self.block.unwrap_or(self.home), is: i.clone(), seen: self.open, testing: self.testing }));
                        self.imports.extend(list.into_iter().map(|i| (i, (start, self.lx.prev_end), line, self.within, self.testing)));
                        continue;
                    }
                    None => { recover(&mut self.lx); continue }
                },
                Start::Type => match owner {
                    Some(o) => { if !self.associated(o) { self.recover(); return false } continue }
                    None => {
                        let mut name = (0, 0);
                        let mut scope = Scope { mods: self.at(), strict: true, ..Scope::default() };
                        item::alias(&mut self.lx, &mut self.diags, &mut scope, &mut name, &mut (0, 0)).map(|a| (name, 0, Sig::Alias(a)))
                    }
                },
            };
            let Some((name, hash, sig)) = found else {
                self.recover();
                if owner.is_some() { return false }
                continue;
            };
            if self.diags.len() == before && owner.is_none() && let text = &self.src[name.0 as usize..name.1 as usize] && names::is_library(text) { self.diags.push(names::only_the_library(text, name)) }
            if self.diags.len() == before && !bad_attr {
                let types = match &sig { Sig::Fn(f) if !self.inner.is_empty() => f.generics.as_ref().map_or(vec![], |g| g.types.clone()), _ => vec![] };
                if let (true, Sig::Fn(f), Some(_)) = (attrs.test, &sig, attrs.panics) && f.ret != Type::Prim(Prim::Unit) {
                    self.diags.push(diag("bad-test", name.0, name.1, "a test with `#[should_panic]` cannot have a result".into()));
                }
                self.add(owner.map(|o| o.name), owner.is_some_and(|o| o.block == Block::Own), name, hash, sig, (start, self.lx.prev_end), line, attrs.test);
                if attrs.test && (attrs.ignored || attrs.panics.is_some()) && let Some(i) = self.items.last_mut() {
                    // What is wrong in the text was reported where it was read.
                    let panic = attrs.panics.map(|at| if at.1 == 0 { "".into() } else { crate::parse::unquoted(self.src.as_bytes(), at).unwrap_or_default().into() });
                    i.expects = crate::Expects { ignored: attrs.ignored, panic };
                }
                if matches!(kind, Start::Fn | Start::ConstFn) && !self.inner.is_empty() { self.inside((start, self.lx.prev_end), types) }
            }
        }
        true
    }

    fn recover(&mut self) { recover(&mut self.lx) }

    /// Go into and out of the groups that calls of macros became. False after an error.
    #[cold]
    fn of_macros(&mut self) -> bool {
        while matches!(self.lx.tok, T::Open | T::Close) {
            if self.lx.tok == T::Open {
                let kind = marks::group(item::text(&self.lx));
                if !matches!(kind, Group::Calls | Group::Braces) {
                    self.diags.push(diag("syntax", self.lx.start, self.lx.end, "a macro that gives items is called with braces, or with a `;` after it".into()));
                    self.lx.stop();
                    return false;
                }
                self.calls.push(kind);
                self.lx.next();
                continue;
            }
            self.lx.next();
            if self.calls.pop() == Some(Group::Calls) {
                if self.lx.tok != T::Semi { self.diags.push(item::unexpected(&self.lx, "`;`")); self.lx.stop(); return false }
                self.lx.next();
            }
        }
        true
    }

    /// What brings a name only for tests: nothing else may write that name. rustc would not know it there, or
    /// it would mean something else. A module that others name as well is known only in itself.
    #[cold]
    fn known_to_tests(&mut self) {
        self.tested.sort_unstable();
        for (at, only) in std::mem::take(&mut self.only) {
            let name = &self.src[at.0 as usize..at.1 as usize];
            let others = || stands_elsewhere(self.src, &self.tested, name, matches!(only, Only::Module(_)));
            match only { Only::Module(m) => if others() { self.draft.modules[m as usize].2 = m }, _ => self.diags.extend(brought_for_tests(name, at, others)) }
        }
    }

    /// The items in a function, which stands at `place`. They are items like others, but known only
    /// there; see `Item::within`.
    fn inside(&mut self, place: (u32, u32), types: Vec<Box<str>>) {
        if self.mods.is_none() && self.inner.iter().all(|i| self.src[i.0..].starts_with("use")) {
            self.mixed |= !self.is_split() && odd_uses(&self.src[..self.lx.prev_end as usize], &self.inner);
            // The function itself deals with them.
            if !self.all { self.passed = true; self.inner.clear(); if self.has_table() { self.lx.stop() } return }
        }
        // Something is wrong before the body of this one, so that there is none.
        if self.body < place.0 && !self.diags.is_empty() { self.inner.clear(); return }
        let name = self.items.last().map_or(String::new(), |i| i.name.clone());
        let (found, open) = (std::mem::take(&mut self.inner), self.body);
        let after = self.lx.clone();
        let begin = |(at, lines): (usize, u32)| {
            let mut lx = after.clone();
            (lx.pos, lx.end, lx.nl) = (at, at as u32, lines);
            lx.next();
            lx
        };
        let starts: Vec<(Lexer, bool)> = found.iter().filter_map(|at| { let lx = begin(*at); inner_item(&lx).map(|is_use| (lx, is_use)) }).collect();
        if starts.is_empty() { self.lx = after; return }
        // Only a table knows what a name means in each block.
        self.mixed |= starts.iter().any(|s| !s.1);
        // Without modules the function itself deals with `use`, which matters here only where others may need it.
        let (apart, table) = (starts.iter().all(|s| s.1), self.mods.is_some() || self.is_split());
        if self.nest == 60 { self.diags.push(diag("too-deep", place.0, place.0 + 1, "these functions are nested too deeply".into())); self.lx = after; return }
        let around = blocks_around(self.src.as_bytes(), open as usize, starts.iter().map(|s| s.0.start));
        // Each block in which something stands is like a module.
        let mut blocks: Vec<(u32, u32)> = around.iter().map(|a| a.unwrap_or((open, place.1))).collect();
        blocks.sort_unstable();
        blocks.dedup();
        if self.blocks.len() + blocks.len() > 30_000 { self.diags.push(diag("unsupported", place.0, place.0 + 1, "there are too many functions with items or a `use` in them".into())); self.lx = after; return }
        let (first, up) = (BLOCKS + self.blocks.len() as u16, self.block);
        for (k, b) in blocks.iter().enumerate() {
            let outer = (0..k).rev().find(|&o| b.1 <= blocks[o].1).map(|o| first + o as u16).or(up);
            self.draft.blocks.push(outer.unwrap_or(self.home));
            self.blocks.push((name.clone(), k as u32, b.0 - place.0));
            if self.apart {
                let around = match outer { Some(o) => &self.marks[(o - BLOCKS) as usize], None => &self.draft.modules[self.home as usize].0 };
                let mut mark = if around.is_empty() { String::new() } else { format!("{around}{SEP}") };
                mark += modules::short(&name).rsplit("::").next().unwrap_or("");
                mark.push(modules::BLOCK);
                let count = self.marked.entry(mark.clone()).or_insert(0);
                *count += 1;
                self.marks.push(format!("{mark}{count}"));
            }
        }
        let block = |at: &Option<(u32, u32)>| first + blocks.iter().position(|b| *b == at.unwrap_or((open, place.1))).unwrap_or(0) as u16;
        if apart && !table { for ((lx, _), at) in starts.iter().zip(&around) { self.late.push((lx.clone(), block(at), self.testing)) } }
        else {
            // In an `impl` of a trait, that is there for them too, which only the table tells them.
            self.mixed |= starts.iter().any(|s| s.1) || name.starts_with('<');
            let outer = (self.within, std::mem::take(&mut self.methods), std::mem::take(&mut self.assoc));
            let types: Vec<_> = types.into_iter().map(|t| (self.whole(&t).into(), place)).collect();
            self.hiding.extend(types);
            let mut done = 0;
            let allows = self.allows;
            let allowed = allowed_in(self.src.as_bytes(), open, allows, &found, begin);
            self.nest += 1;
            for ((lx, _), at) in starts.into_iter().zip(&around) {
                // The keyword may stand on a line after its attributes.
                if lx.start < done { continue }
                // In a block of its own, it is known only in that.
                self.within = Some(at.unwrap_or(place));
                self.block = Some(block(at));
                self.allows = allowed.iter().rfind(|a| (a.0..a.1).contains(&lx.start)).map_or(allows, |a| a.2);
                self.lx = lx;
                self.items(None, true);
                done = self.lx.prev_end;
            }
            self.nest -= 1;
            self.allows = allows;
            (self.within, self.methods, self.assoc) = outer;
            self.block = up;
        }
        self.lx = after;
    }

    /// The rest of a function, and whether it has a body. `before`: how many errors there were
    /// before it.
    fn function(&mut self, owner: Option<Owner>, attrs: Attrs, before: usize) -> Option<((u32, u32), u32, FnSig, bool)> {
        let mods = self.at();
        let lx = &mut self.lx;
        let around = owner.and_then(|o| o.around);
        let mut h = Header { scope: Scope { mods, ..Scope::inside(owner.map(|o| o.name), around.map(|a| &**a)) }, may_end: owner.is_some_and(|o| o.block == Block::Trait), ..Header::default() };
        h.scope.gen_.around = around.cloned();
        item::header(lx, &mut self.diags, &mut h);
        // After a header error, look for the body so that scanning can go on.
        while self.diags.len() > before && !matches!(lx.tok, T::LBrace | T::Semi | T::Eof | T::Fn | T::Bad) { lx.next() }
        if lx.tok == T::Semi && h.may_end && self.diags.len() == before { lx.next(); return Some((h.name, h.hash, h.sig(), false)) }
        let fragment = lx.tok == T::Open && marks::group(item::text(lx)) == Group::Block;
        if fragment { lx.next() }
        if lx.tok != T::LBrace { return None }
        let open = lx.start;
        self.inner.clear();
        self.body = open;
        let (end, nl) = skip_body(lx.src, lx.end as usize, &mut self.inner);
        let Some(end) = end else {
            self.diags.push(why_unclosed(lx.src, open));
            // Probably a missing `}`: carry on from the next item that starts a line.
            lx.pos = open as usize + 1;
            return None;
        };
        for i in &mut self.inner { i.1 += lx.nl }
        lx.nl += nl;
        lx.pos = end;
        lx.end = end as u32;
        lx.next();
        if fragment && lx.tok == T::Close { lx.next() }
        let bare = h.params.is_empty() && h.scope.gen_.is_empty();
        let plain = bare && matches!(&h.ret, Type::Prim(Prim::Unit | Prim::Never) | Type::Named(_) | Type::Of(_) | Type::Result(_));
        let (name, at) = (&self.src[h.name.0 as usize..h.name.1 as usize], h.name);
        let is_root = self.is_root();
        let mut bad = |code, m: &str| self.diags.push(diag(code, at.0, at.1, m.into()));
        if owner.is_some() {
            if attrs.test { bad("bad-test", "a test cannot be part of an `impl` block") }
        } else if self.within.is_some() && (attrs.test || name == "main") {
            bad("unsupported", "tests and `main` must stand outside of other functions");
        } else if !is_root && name == "main" {
            // It is a function like others there.
        } else if name == "main" && self.testing && !attrs.test {
            bad("unsupported", "`main` cannot be there only for tests");
        } else if name == "main" && attrs.test {
            bad("bad-main", "`main` cannot be a test");
        } else if name == "main" && !plain {
            bad("bad-main", "`main` takes no parameters, and returns nothing or a `Result<(), E>`");
        } else if attrs.test && !plain {
            bad("bad-test", "a test takes no parameters, and returns nothing or a `Result<(), E>`");
        }
        Some((at, h.hash, h.sig(), true))
    }

    /// `type Name ..;` in a block. False after an error.
    fn associated(&mut self, owner: Owner) -> bool {
        let mods = self.at();
        let (lx, diags) = (&mut self.lx, &mut self.diags);
        if lx.tok != T::Ident { diags.push(item::unexpected(lx, "the name of the type")); return false }
        let (at, name) = ((lx.start, lx.end), &self.src[lx.start as usize..lx.end as usize]);
        lx.next();
        let mut scope = Scope { mods, strict: true, ..Scope::inside(Some(owner.name), owner.around.map(|a| &**a)) };
        if owner.block == Block::Own { diags.push(diag("unsupported", at.0, at.1, "types inside `impl` are only for traits; declare it outside".into())); return false }
        let own = lx.tok == T::Lt;
        if own {
            let types = scope.gen_.types.len();
            (scope.gen_.lasting, scope.gen_.outlives, scope.gen_.bounds) = Default::default();
            if !generics(lx, diags, &mut scope) { return false }
            if scope.gen_.types.len() > types { diags.push(diag("unsupported", at.0, at.1, "associated types with type parameters are not supported, only with lifetimes; put the parameter on the trait or method instead".into())); return false }
            if owner.block == Block::Impl && !where_clauses(lx, diags, &mut scope) { return false }
        }
        // What it asks for itself, without what the block does.
        let family = |gen_: &mut crate::written::Generics| Family { gen_: std::mem::take(gen_), at };
        let what = if owner.block == Block::Impl {
            if lx.tok != T::Eq { diags.push(item::unexpected(lx, "`=` and a type")); return false }
            lx.next();
            let Some(t) = ty(lx, diags, true, &mut scope, 0) else { return false };
            if own { if !where_clauses(lx, diags, &mut scope) { return false } Associated::Own(family(&mut scope.gen_), t) } else { Associated::Is(t) }
        } else {
            let mut list = vec![];
            let asked = (std::mem::take(&mut scope.gen_.loose), std::mem::take(&mut scope.gen_.lasting));
            let this = Type::Assoc(Box::new((Type::Param(0), None, name.into())));
            if lx.tok == T::Colon {
                lx.next();
                if bounds(lx, diags, &mut scope, 0, &mut list, Some(&this)).is_none() { return false }
            }
            if lx.tok == T::Eq { diags.push(diag("unsupported", lx.start, lx.end, "defaults for associated types are not supported; remove `= ..` and write `type Name = ..;` in each `impl`".into())); return false }
            let (loose, lives) = (!scope.gen_.loose.is_empty(), scope.gen_.lasting.iter().map(|l| l.1).collect());
            if own {
                scope.gen_.lasting = asked.1;
                if !where_clauses(lx, diags, &mut scope) { return false }
                if !scope.gen_.bounds.is_empty() || scope.gen_.lasting.iter().any(|l| !matches!(l.0, Type::Param(_))) { diags.push(diag("unsupported", at.0, at.1, "in the `where` of an associated type, only what lasts as long as a lifetime is supported, as in `where Self: 'a`".into())); return false }
            }
            Associated::Bounds(AssocSig { name: name.into(), bounds: list, loose, lives, own: own.then(|| Box::new(family(&mut scope.gen_))) })
        };
        if lx.tok != T::Semi { diags.push(item::unexpected(lx, "`;`")); return false }
        lx.next();
        if self.assoc.iter().any(|a| &*a.0 == name) { diags.push(diag("duplicate-name", at.0, at.1, format!("type `{name}` is declared twice"))) }
        self.assoc.push((name.into(), what));
        true
    }

    /// The rest of `trait Name { .. }`. False if it could not be read to its end.
    fn trait_block(&mut self, start: u32, line: u32) -> bool {
        let (src, mods) = (self.src, self.at());
        // Only in its block can its functions be called as methods, and nothing there says its name.
        self.mixed |= self.within.is_some();
        let at = (self.lx.start, self.lx.end);
        let name = &*self.whole(&src[at.0 as usize..at.1 as usize]);
        let (lx, diags) = (&mut self.lx, &mut self.diags);
        if lx.tok != T::Ident { diags.push(item::unexpected(lx, "the name of the trait")); return false }
        let own = &src[at.0 as usize..at.1 as usize];
        if own == "str" || item::prim(own.as_bytes()).is_some() { diags.push(diag("reserved-name", at.0, at.1, format!("`{own}` is the name of a built-in type"))) }
        if names::is_library(own) { diags.push(names::only_the_library(own, at)) }
        lx.next();
        let mut scope = Scope { mods, this: Some(Type::Param(0)), ..Scope::default() };
        scope.gen_.types.push("Self".into());
        if lx.tok == T::Lt && !generics(lx, diags, &mut scope) { return false }
        let mut supers = vec![];
        if lx.tok == T::Colon {
            lx.next();
            scope.strict = true;
            if bounds(lx, diags, &mut scope, 0, &mut supers, Some(&Type::Param(0))).is_none() { return false }
            scope.strict = false;
            if scope.gen_.loose.contains(&Type::Param(0)) { diags.push(diag("syntax", at.0, at.1, "`?Sized` says nothing here, where nothing asks for a size; leave it out".into())) }
        }
        if !where_clauses(lx, diags, &mut scope) { return false }
        if lx.tok != T::LBrace { diags.push(item::unexpected(lx, "`{`")); return false }
        // `where Self: Other` asks for it just as `trait Name: Other` does.
        for b in std::mem::take(&mut scope.gen_.bounds) {
            if crate::families::is_family(&b.of.name) { diags.push(diag("unsupported", at.0, at.1, "a trait cannot say here what an associated type with lifetimes of another trait is; say it in the bounds of the functions that need it".into())); return false }
            if b.ty != Type::Param(0) { scope.gen_.bounds.push(b) } else if !supers.contains(&b.of) { supers.push(b.of) }
        }
        // Whatever a function in it is called for has the trait.
        let args = (1..scope.gen_.types.len() as u8).map(Type::Param).collect();
        let lives = (0..scope.gen_.lives.len() as u8).map(|i| FIRST + i).collect();
        scope.gen_.bounds.insert(0, Bound { ty: Type::Param(0), of: TraitRef { name: name.into(), lives, args, assoc: vec![] } });
        let around = Arc::new(Around { gen_: scope.gen_, this: Type::Param(0), of: None });
        let sig = TraitSig { around: around.clone(), supers, assoc: vec![], methods: vec![], families: Few(None) };
        self.add(None, false, at, 0, Sig::Trait(sig), (start, start), line, false);
        let i = self.items.len() - 1;
        self.block(Owner { name, around: Some(&around), block: Block::Trait }, i);
        if let Sig::Trait(t) = &mut self.items[i].sig {
            t.methods = std::mem::take(&mut self.methods);
            for (_, a) in self.assoc.drain(..) { if let Associated::Bounds(a) = a { t.assoc.push(a) } }
        }
        true
    }
    /// The items of a block from its `{`, to just after its `}`. Item `i` stands for it.
    fn block(&mut self, owner: Owner, i: usize) {
        let open = self.lx.start;
        self.lx.next();
        (self.methods, self.assoc) = Default::default();
        if self.items(Some(owner), false) {
            if self.lx.tok == T::Eof { self.diags.push(why_unclosed(self.lx.src, open)) } else if self.lx.tok == T::RBrace { self.lx.next() }
        }
        if let Some(i) = self.items.get_mut(i) { i.end = self.lx.prev_end }
    }

    /// The rest of `impl Name { .. }` or `impl Trait for Type { .. }`. False if it could not be
    /// read to its end.
    fn impl_block(&mut self, start: u32, line: u32, danger: bool) -> bool {
        let (src, mods, first) = (self.src, self.at(), self.mods.is_none() && self.is_split());
        let before = if first { self.whole("") } else { String::new() };
        let (lx, diags) = (&mut self.lx, &mut self.diags);
        let mut scope = Scope { mods, counted: true, ..Scope::default() };
        if lx.tok == T::Lt && !generics(lx, diags, &mut scope) { return false }
        let mut at = (lx.start, lx.end);
        crate::written::no_defaults(diags, &mut scope, at);
        // Is it `impl Trait for`?
        let mut look = lx.clone();
        let (mut depth, mut own) = (0, false);
        while !matches!(look.tok, T::LBrace | T::Eof | T::Bad) && look.src[look.start as usize..look.end as usize] != *b"where" && !(matches!(look.tok, T::For | T::Semi) && depth == 0) {
            match look.tok { T::Lt | T::LParen => depth += 1, T::Gt | T::RParen => depth -= 1, T::Shl => depth += 2, T::Shr => depth -= 2, T::SelfType => own = true, _ => {} }
            look.next();
        }
        let mut first_named = (0, 0);
        let of = if look.tok == T::For {
            // `impl Add<&Self> for Type`: the type comes later, but has to be known first.
            if own {
                look.next();
                first_named = (look.start, look.end);
                let Some(this) = ty(&mut look, diags, true, &mut scope, 0) else { return false };
                scope.this = Some(this);
            }
            let Some(of) = trait_ref(lx, diags, &mut scope, 0) else { return false };
            if lx.tok != T::For { diags.push(item::unexpected(lx, "`for`")); return false }
            at.1 = lx.prev_end;
            lx.next();
            Some(of)
        } else {
            if !self.library && lx.src[lx.start as usize..lx.end as usize] == *b"dyn" { diags.push(diag("unsupported", lx.start, lx.end, "an `impl` for a `dyn` itself is not supported; give the trait a function with a body, or write one that takes `&dyn Trait`".into())); return false }
            if !matches!(lx.tok, T::Ident | T::Up | T::SelfValue | T::Open) && !self.library { diags.push(item::unexpected(lx, "the name of a struct or enum")); return false }
            None
        };
        // The library adds to types that have no name, as in `impl<T> [T]`.
        let (named, this) = if let Some(this) = &scope.this { *lx = look; (first_named, this.clone()) } else {
            let named = (lx.start, lx.end);
            let Some(mut this) = ty(lx, diags, true, &mut scope, 0) else { return false };
            if of.is_none() && !self.aliases.borrow().is_empty() { stands_for(&mut this, &before, &self.aliases.borrow()) }
            scope.this = Some(this.clone());
            (named, this)
        };
        scope.counted = false;
        if !where_clauses(lx, diags, &mut scope) { return false }
        if lx.tok != T::LBrace { diags.push(item::unexpected(lx, "`{`")); return false }
        let span = (at.0, lx.prev_end);
        let unsettled = |g: &crate::written::Generics, this: &Type, of: Option<&TraitRef>, assoc: &[&Type]| crate::written::unsettled(g, this, of, assoc).first()
            .map(|n| diag("unused-parameter", span.0, span.1, format!("nothing in this header says what `{n}` is; it must be in the type{}", if of.is_some() { " or in the trait" } else { "" })));
        let Some(of) = of else {
            if danger { diags.push(diag("syntax", at.0, at.0 + 1, "only an `impl` of a trait can be `unsafe`".into())) }
            diags.extend(unsettled(&scope.gen_, &this, None, &[]));
            let named_as = match &this { Type::Named(n) => n.to_string(), Type::Of(o) => o.name.to_string(), _ => src[named.0 as usize..named.1 as usize].to_string() };
            let simple = Type::Named((*named_as).into());
            let name = if self.library { kind_name(&this) } else { format!("{before}{named_as}") };
            if !self.library {
                let given = match &this { Type::Of(of) => [of.lives.len(), of.args.len()], _ => [0; 2] };
                if matches!(this, Type::Of(_) | Type::Named(_)) { self.impls.push((named, given, name.clone(), self.testing)) } else {
                    diags.push(diag("unknown-type", named.0, named.1, "only a struct or enum of this file can have an `impl` block; use a function, or a trait".into()));
                }
            }
            let count = self.items.len();
            let around = (this != simple || !scope.gen_.is_empty()).then(|| Arc::new(Around { gen_: scope.gen_, this, of: None }));
            self.block(Owner { name: &name, around: around.as_ref(), block: Block::Own }, usize::MAX);
            let functions = self.items.get(count..).is_some_and(|l| l.iter().any(|i| matches!(i.sig, Sig::Fn(_))));
            if let Some(around) = around && !functions && !self.library {
                // The bounds are looked at with the functions, so here is one that nobody can call.
                let mut lx = Lexer::new(NOTHING, false);
                for _ in 0..2 { lx.next() }
                let mut h = Header { scope: Scope { mods, ..Scope::inside(Some(&name), Some(&around)) }, ..Header::default() };
                h.scope.gen_.around = Some(around);
                item::header(&mut lx, &mut self.diags, &mut h);
                self.put(format!("{name}::?{count}"), at, 0, Sig::Fn(h.sig()), at, line, false);
            }
            return true;
        };
        let mut name = format!("{before}<");
        this.write_whole(&mut name);
        name += " as ";
        of.write_whole(&mut name);
        name += ">";
        let around = Arc::new(Around { gen_: scope.gen_, this, of: Some(of.clone()) });
        let sig = ImplSig { around: around.clone(), of, danger, assoc: vec![], methods: vec![], families: Few(None), types: Few(None) };
        if !self.is_root() { self.homes.push((name[..].into(), self.home)) }
        self.open = PUBLIC;
        self.put(name.clone(), at, 0, Sig::Impl(sig), (start, start), line, false);
        let i = self.items.len() - 1;
        self.block(Owner { name: &name, around: Some(&around), block: Block::Impl }, i);
        if let Sig::Impl(s) = &mut self.items[i].sig {
            s.methods = self.methods.drain(..).map(|m| m.name).collect();
            for (name, a) in self.assoc.drain(..) { match a { Associated::Is(t) => s.assoc.push((name, t)), Associated::Own(of, ty) => s.families.0.get_or_insert_default().push(Member { name, ty, of }), Associated::Bounds(_) => {} } }
            let mut points = false;
            for t in [&s.around.this].into_iter().chain(&s.of.args) { t.walk(&mut |t| points |= matches!(t, Type::Pointer(_)) && !t.lifetimes().is_empty()) }
            if points && !self.library { self.diags.push(diag("unsupported", at.0, at.1, "an `impl` for function pointers with references is not supported; wrap the function pointer in a tuple struct".into())) }
            self.diags.extend(unsettled(&s.around.gen_, &s.around.this, Some(&s.of), &s.assoc.iter().map(|a| &a.1).collect::<Vec<_>>()));
        }
        true
    }

    fn add(&mut self, owner: Option<&str>, own: bool, at: (u32, u32), hash: u32, sig: Sig, place: (u32, u32), line: u32, is_test: bool) {
        let short = &self.src[at.0 as usize..at.1 as usize];
        // There may be any number of constants named `_`, and nothing refers to them.
        let name = match owner { Some(o) => format!("{o}::{short}"), None if short == "_" => self.whole(&format!("_#{}", self.items.len())), None => self.whole(short) };
        // Only plain functions and constants come with the hash of their full name.
        let hash = if name.len() == short.len() { hash } else { 0 };
        let (name, hash) = if owner.is_some_and(|o| !o.starts_with('<')) { self.numbered(name, &sig) } else { (name, hash) };
        if let Some(o) = owner && !o.starts_with('<') && let Some(m) = self.mods {
            // An `impl` may stand in another module than its type.
            if m.home_of(o) != self.home + self.file.as_ref().map_or(0, |f| f.base) { self.homes.push((name[..].into(), self.home)) }
            let everywhere = matches!(self.open, PUBLIC | kept::ROOT) || self.open == 0 && self.file.as_ref().is_none_or(|f| f.is_first());
            if own && !everywhere { self.hidden.push((name[..].into(), self.open)) }
        }
        if owner.is_none() && self.mods.is_none() && self.is_split() {
            let least = match &sig { Sig::Struct(s) => s.fields.iter().map(|f| f.open).min().unwrap_or(crate::OPEN), _ => crate::OPEN };
            let made = if least < self.level { self.further_out(least) } else { self.open };
            self.draft.items.push(modules::Own::new(self.block.unwrap_or(self.home), short, &name, &sig, self.open, made))
        }
        self.put(name, at, hash, sig, place, line, is_test);
    }
    /// The name of a function in a block like `impl S<i32>`, if one like `impl S<u8>` before it has one of the same name: then
    /// the later one is `S::f‹1`, and `twins` finds them. Whether both blocks can be for one type is asked where it is checked.
    /// With its hash.
    fn numbered(&self, name: String, sig: &Sig) -> (String, u32) {
        let hash = lex::hash(name.as_bytes());
        match self.names.find(&self.items, name.as_bytes(), hash) { Ok(i) if crate::block_of(sig).is_some() || crate::block_of(&self.items[i].sig).is_some() => self.next_number(name, hash, i, sig), _ => (name, hash) }
    }
    /// `i`: the first item of this name.
    #[cold]
    #[inline(never)]
    fn next_number(&self, name: String, hash: u32, mut i: usize, sig: &Sig) -> (String, u32) {
        let within = self.within.filter(|_| !self.apart).map(|w| Box::new(vec![w]));
        let mut this = (name.clone(), hash);
        // `impl S` says no types: it is for the one with the defaults.
        let of = |s: &Sig| crate::block_of(s).map(|a| a.this.clone());
        let own = of(sig);
        for n in 1..modules::MAX_TWINS {
            let old = &self.items[i];
            if old.within != within || !matches!((&old.sig, sig), (Sig::Fn(_), Sig::Fn(_))) || of(&old.sig) == own { return this }
            this.0 = format!("{name}{IN}{n}");
            this.1 = lex::hash(this.0.as_bytes());
            match self.names.find(&self.items, this.0.as_bytes(), this.1) { Ok(next) => i = next, Err(_) => return this }
        }
        (name, hash)
    }
    /// Add an item. `at`: where its name stands. `hash`: that of the name, or 0.
    fn put(&mut self, name: String, at: (u32, u32), hash: u32, mut sig: Sig, (start, end): (u32, u32), line: u32, is_test: bool) {
        let hash = if hash == 0 { lex::hash(name.as_bytes()) } else { hash };
        // One with a name of its own is known by that.
        let within = self.within.filter(|_| !self.apart);
        if let Some(i) = self.names.insert(&self.items, name.as_bytes(), hash) {
            let old = &mut self.items[i];
            // The same thing may be declared in several functions.
            let same = match (&old.sig, &sig) { (Sig::Const(a), Sig::Const(b)) => a == b && matches!((&a.ty, &a.value), (Type::Prim(_), crate::ConstValue::Bits(_))), (Sig::Use(a), Sig::Use(b)) => a == b, _ => false };
            let twice = within.is_some_and(|at| old.within.as_ref().map_or(self.again.contains(&(i as u32, at)), |w| w.contains(&at)));
            if same && !twice { self.also.push((i, self.block.unwrap_or(self.home))) }
            if let (true, false, Some(at)) = (same, twice, within) { match &mut old.within { Some(w) => w.push(at), None => self.again.push((i as u32, at)) } return }
            if same && !twice && old.within.is_some() { old.within = None; return }
            self.clashes.set(self.clashes.get() || within.is_some() || old.within.is_some());
            if self.mods.is_none() && (matches!(sig, Sig::Impl(_)) || name.contains("::")) { self.early.push(self.diags.len()) }
            self.diags.push(clash(&self.items[i], within, &name, &sig, at));
        }
        // Counting from the item before keeps this fast when all stand on one line.
        let (from, before) = self.items.last().filter(|i| i.start <= start).map_or((0, 0), |i| (i.start, i.col));
        let gap = &self.src.as_bytes()[from as usize..start as usize];
        let (gap, before) = match gap.iter().rposition(|&c| c == b'\n') { Some(i) => (&gap[i + 1..], 0), None => (gap, before) };
        let col = before + crate::columns::count(gap);
        if let Sig::Fn(f) = &mut sig && f.generics.as_ref().is_some_and(|g| !g.types.is_empty() || !g.opaque.is_empty()) {
            f.body = Some(Arc::new(Body { text: self.src[start as usize..end as usize].into(), col }));
        }
        if let Sig::Const(c) = &mut sig && c.at.1 > start {
            let src = self.src.as_bytes();
            let before = &src[start as usize..c.at.1 as usize];
            let lines = src[c.at.0 as usize..c.at.1 as usize].iter().filter(|&&c| c == b'\n').count() as u32;
            c.at = (lines, before.iter().rposition(|&c| c == b'\n').map_or_else(|| col + crate::columns::count(before), |i| crate::columns::count(&before[i + 1..])));
        }
        self.seen.push(self.open);
        if self.file.is_some() { self.named_at.push(at) }
        if let Some(b) = self.block { self.stands.push((name.clone(), b)) }
        self.items.push(Item { name, sig, start, end, line, col, is_test, expects: Default::default(), testing: self.testing, within: within.map(|w| Box::new(vec![w])), allows: self.allows });
    }

    /// Make items of what `use` names, which must exist.
    fn bring_in(&mut self) {
        let (mut list, src, mut own) = (std::mem::take(&mut self.imports), self.src, self.items.len());
        for i in &mut list { names::at_root(std::slice::from_mut(&mut i.0), &mut self.diags) }
        self.open = PUBLIC;
        // What stands there itself hides what a `*` brings, so that comes last.
        let starred = |i: &Import| src.as_bytes()[i.at.0 as usize] == b'*';
        for (i, place, line, within, testing) in list.iter().filter(|l| !starred(&l.0)).chain(list.iter().filter(|l| starred(&l.0))) {
            (self.within, self.testing) = (*within, *testing);
            let star = starred(i);
            if i.name.is_empty() || star && self.names.find(&self.items, i.name.as_bytes(), lex::hash(i.name.as_bytes())).is_ok_and(|k| k < own || matches!(&self.items[k].sig, Sig::Use(p) if *p == i.path)) { continue }
            let mut name = i.name.to_string();
            // The same can be brought in without a name more than once.
            while name.starts_with("_ ") && self.names.find(&self.items, name.as_bytes(), lex::hash(name.as_bytes())).is_ok() { name += " again" }
            self.put(name, i.at, 0, Sig::Use(i.path.clone()), *place, *line, false);
            if !star { own = self.items.len() }
        }
        for (i, place, line, within, testing) in list {
            (self.within, self.testing) = (within, testing);
            let mut path = i.path.to_string();
            for _ in 0..8 {
                let (first, rest) = path.split_once("::").map_or((&*path, ""), |(a, b)| (a, b));
                let found = self.names.find(&self.items, first.as_bytes(), lex::hash(first.as_bytes())).ok();
                let Some(Sig::Use(to)) = found.map(|i| &self.items[i].sig).filter(|_| !rest.is_empty()) else { break };
                path = format!("{to}::{rest}");
            }
            if names::in_library(&path) && names::exists(&path) { continue }
            let (first, rest) = path.split_once("::").map_or((&*path, ""), |(a, b)| (a, b));
            let found = self.names.find(&self.items, first.as_bytes(), lex::hash(first.as_bytes())).ok().map(|i| &self.items[i]);
            if let Some(d) = found.filter(|f| f.testing && !testing).map(|f| modules::only_for_tests(f, i.at)) { self.diags.push(d) }
            let found = found.map(|f| &f.sig);
            if i.itself && found.is_some_and(|f| !matches!(f, Sig::Use(_))) && !(rest.is_empty() && found.is_some_and(|f| f.holds())) { self.diags.push(diag("unknown-path", i.at.0, i.at.1, names::not_itself(&path))); continue }
            let variants: Vec<Box<str>> = match found { Some(Sig::Struct(s)) => s.variants.iter().flatten().map(|v| v.name.clone()).collect(), _ => vec![] };
            if i.name.is_empty() && !variants.is_empty() && rest.is_empty() {
                for v in variants {
                    if names::is_library(&v) { self.diags.push(names::only_the_library(&v, i.at)) }
                    // What has this name itself hides it.
                    if self.names.find(&self.items, v.as_bytes(), lex::hash(v.as_bytes())).is_ok() { continue }
                    self.put(v.to_string(), i.at, 0, Sig::Use(format!("{path}::{v}").into()), place, line, false);
                }
            } else if !(found.is_some_and(|f| !matches!(f, Sig::Use(_))) && (rest.is_empty() && !i.name.is_empty() || variants.iter().any(|v| **v == *rest))) {
                self.diags.push(diag("unknown-path", i.at.0, i.at.1, format!("there is no `{path}` in this file")));
            }
        }
    }

    /// Every `impl` block must be for a struct or enum of this file. True if the file must be read again, now that it is known
    /// for which aliases there is one.
    fn check_impls(&mut self) -> bool {
        let mut again = false;
        for ((s, e), given, name, testing) in std::mem::take(&mut self.impls) {
            let name = &*name;
            let found = self.names.find(&self.items, name.as_bytes(), lex::hash(name.as_bytes())).ok();
            if let Some((of, sig @ (Sig::Struct(_) | Sig::Alias(_)))) = found.map(|i| (&self.items[i], &self.items[i].sig)).filter(|f| f.0.known_at(s, e)) {
                let generics = match sig { Sig::Struct(d) => &d.generics, Sig::Alias(a) => &a.generics, _ => &None };
                if of.testing && !testing { self.diags.push(modules::only_for_tests(of, (s, e))) }
                let has = generics.as_ref().map_or([0; 2], |g| [g.lives.len(), g.types.len()]);
                for (k, what) in ["lifetime", "type"].into_iter().enumerate() {
                    if given[k] == has[k] || k == 1 && given[1] < has[1] && generics.as_ref().is_some_and(|g| g.defaults.len() >= has[1] - given[1]) { continue }
                    let fix = (given == [0; 2] && has[1] == 0).then(|| insert(e, &format!("<{}>", vec!["'_"; has[0]].join(", ")), "leave the lifetimes open"));
                    let m = format!("`{name}` has {} {what} parameter{}, but this gives {}", has[k], if has[k] == 1 { "" } else { "s" }, given[k]);
                    self.diags.push(crate::diag_fix(if given[k] == 0 { ["missing-lifetime", "missing-type"][k] } else { "wrong-count" }, s, e, m, fix));
                }
                if let Sig::Alias(a) = sig {
                    let mut all = self.aliases.borrow_mut();
                    if all.iter().any(|a| a.0 == name) { self.diags.push(diag("unsupported", s, e, format!("this `impl` block for the alias `{name}` is not supported; name what it stands for"))); continue }
                    all.push((name.into(), a.clone()));
                    again = true;
                }
                continue;
            }
            let structs = self.items.iter().filter(|i| matches!(i.sig, Sig::Struct(_))).map(|i| i.name.as_bytes());
            let fix = crate::suggest(name.as_bytes(), structs)
                .map(|n| Fix { description: format!("use `{n}`"), start: s, end: e, replacement: n });
            self.diags.push(crate::diag_fix("unknown-type", s, e, format!("there is no struct or enum `{name}` in this file"), fix));
        }
        again
    }
}

/// Is it an alias like `type Result<T> = ..;`?
fn takes_one(s: &Sig) -> bool {
    matches!(s, Sig::Alias(a) if a.generics.as_ref().is_some_and(|g| g.types.len() == 1 && g.lives.is_empty() && g.numbers.is_empty() && g.defaults.is_empty()))
}
/// A file with a `Result<T>` of its own nearly always only says that: with one argument, it can be no other. Is there one with more
/// arguments, or a `Result::`? True also where that is not plain to see.
fn names_result_oddly(src: &str) -> bool {
    let b = src.as_bytes();
    let part = |c: &u8| *c == b'_' || *c >= 0x80 || c.is_ascii_alphanumeric();
    src.match_indices("Result").any(|(i, w)| {
        let (before, rest) = (&b[..i], &b[i + w.len()..]);
        // `std::result::Result` is always that one.
        if before.last().is_some_and(part) || rest.first().is_some_and(part) || before.ends_with(b"result::") { return false }
        let mut rest = rest.trim_ascii_start();
        if !rest.starts_with(b"<") { return rest.starts_with(b":") && !rest.starts_with(b": ") || rest.starts_with(b"/") }
        let mut depth = 0;
        while let [c, after @ ..] = rest {
            match c {
                b'<' | b'(' | b'[' => depth += 1,
                b'>' | b')' | b']' => { depth -= 1; if depth == 0 { return false } }
                b'-' if after.starts_with(b">") => { rest = &after[1..]; continue }
                b',' if depth == 1 => return true,
                b'$' | b'{' | b'/' | b'"' | b';' => if !(*c == b';' && depth > 1) { return true },
                _ => {}
            }
            rest = after;
        }
        true
    })
}

/// Put what an alias stands for in its place. `before`: what is before its name in a function.
#[cold]
#[inline(never)]
fn stands_for(t: &mut Type, before: &str, aliases: &[(String, crate::AliasSig)]) {
    // One may stand for another, but not without end.
    for _ in 0..=aliases.len() {
        let (name, lives, mut args) = match &*t { Type::Named(n) => (n, vec![], vec![]), Type::Of(o) => (&o.name, o.lives.clone(), o.args.clone()), _ => return };
        let name = format!("{before}{name}");
        let Some((_, a)) = aliases.iter().find(|a| a.0 == name) else { return };
        if let Some(g) = &a.generics {
            for (i, d) in g.defaults.iter() { if *i as usize == args.len() { args.push(crate::instance::subst_type(d, &lives, &args)) } }
        }
        *t = crate::instance::subst_type(&a.ty, &lives, &args);
    }
}

/// What is wrong with an item that has the name of `old`. `at`: where that stands.
fn clash(old: &Item, within: Option<(u32, u32)>, name: &str, sig: &Sig, at: (u32, u32)) -> Diag {
    // Rust keeps the names of types apart from others.
    let is_type = |s: &Sig| matches!(s, Sig::Struct(_) | Sig::Trait(_) | Sig::Alias(_));
    if let Sig::Impl(_) = sig {
        diag("conflicting-impls", at.0, at.1, "this trait is already implemented for this type".into())
    } else if old.within != within.map(|w| Box::new(vec![w])) {
        diag("unsupported", at.0, at.1, format!("`{name}` is declared elsewhere in this file too; what stands in a function needs a name of its own"))
    } else if let (Sig::Fn(a), Sig::Fn(b)) = (&old.sig, sig)
        && let (Some(a), Some(b)) = (a.generics.as_ref().and_then(|g| g.around.as_ref()), b.generics.as_ref().and_then(|g| g.around.as_ref()))
        && a.this != b.this
    {
        diag("unsupported", at.0, at.1, format!("methods named `{name}` for different type arguments are not supported; give them different names or define a trait"))
    } else if is_type(&old.sig) != is_type(sig) {
        diag("unsupported", at.0, at.1, format!("`{name}` is both a type and something else; use different names"))
    } else {
        diag("duplicate-name", at.0, at.1, format!("`{name}` is defined more than once"))
    }
}

/// How the methods of a type that is part of the language are named.
fn kind_name(t: &Type) -> String {
    match t {
        Type::Slice(_) => "[]".into(), Type::Array(_) => "[;]".into(), Type::Vec(_) => "Vec".into(), Type::Option(_) => "Option".into(), Type::Result(_) => "Result".into(),
        Type::Of(of) => of.name.to_string(),
        Type::Dyn(of) => std::iter::once(&*of.0.name).chain(of.2.iter().map(|m| &**m)).collect::<Vec<_>>().join("+"),
        t => { let mut s = String::new(); t.write(&mut s); s }
    }
}

/// The body that starts at `open` runs to the end of the file. Say why.
#[cold]
pub(crate) fn why_unclosed(s: &[u8], open: u32) -> Diag {
    let report = |code, at: usize, len: usize, msg: &str| diag(code, at as u32, (at + len) as u32, msg.into());
    // After a missing quote, text and code swap places, so the first string
    // that spans lines is the likely culprit.
    let mut long_string = None;
    let mut p = open as usize;
    while p < s.len() {
        let special = if matches!(s[p], b'"' | b'\'' | b'/') { skip_special(s, p) } else { None };
        let Some((q, newlines)) = special else { p += 1; continue };
        if s[p] == b'"' {
            if q == s.len() && (q == p + 1 || !matches!(s[q - 1], b'"' | b'#')) {
                return report("unclosed-string", long_string.unwrap_or(p), 1, "this string is never closed");
            }
            if newlines > 0 && long_string.is_none() { long_string = Some(p) }
        } else if s[p..].starts_with(b"/*") && q == s.len() && !s[p + 2..].ends_with(b"*/") {
            return report("unclosed-comment", p, 2, "this comment is never closed");
        }
        p = q;
    }
    report("unclosed-brace", open as usize, 1, "this `{` is never closed")
}

/// Continue at the next line that starts, in column 1, like an item.
fn recover(lx: &mut Lexer) {
    let s = lx.src;
    let mut p = lx.pos;
    while let Some(i) = s[p.min(s.len())..].iter().position(|&c| c == b'\n') {
        p += i + 1;
        lx.nl += 1;
        let line = &s[p..];
        if [&b"fn "[..], b"pub ", b"#[", b"struct ", b"enum ", b"impl ", b"impl<", b"const ", b"trait ", b"type ", b"use "].iter().any(|w| line.starts_with(w)) {
            lx.pos = p;
            return lx.next();
        }
    }
    lx.stop();
}

/// Does it take a table to say what the `use`s in a function mean? One that is only a name, or has `{self}` or `{}` in it, or
/// that begins with a name while there is a `*` that may bring that, or with one that the library has everywhere.
fn odd_uses(src: &str, starts: &Inner) -> bool {
    let (mut stars, mut owns) = (0, 0);
    for &(at, _) in starts {
        let rest = src[at + 3..].trim_ascii_start();
        if ["std::", "core::"].iter().any(|s| rest.starts_with(s)) { stars += rest[..rest.find(';').unwrap_or(rest.len())].contains('*') as u32; continue }
        let mut lx = Lexer::new(src, false);
        lx.pos = at + 3;
        lx.next();
        let first = item::text(&lx);
        let named = !matches!(first, b"crate" | b"self" | b"super" | b"::");
        // What is known without any `use` may be meant, or stand in the way.
        if named && std::str::from_utf8(first).is_ok_and(|n| names::everywhere(n).is_some()) { return true }
        owns += named as u32;
        let (mut before, mut count) = (T::Eof, 0);
        while !matches!(lx.tok, T::Semi | T::Eof | T::Bad) {
            if count > 0 && lx.tok == T::SelfValue || before == T::LBrace && lx.tok == T::RBrace || named && count == 1 && lx.tok != T::PathSep || !named && count == 3 && lx.tok == T::As { return true }
            stars += (lx.tok == T::Star) as u32;
            (before, count) = (lx.tok, count + 1);
            lx.next();
        }
        if named && count == 1 { return true }
    }
    stars > 0 && owns > 0 && starts.len() > 1
}

/// Is this an item inside a function that `scan` finds, and is it a `use`?
pub(crate) fn inner_item(lx: &Lexer) -> Option<bool> {
    let mut lx = lx.clone();
    while matches!(lx.tok, T::Hash | T::OuterDoc) {
        let attribute = lx.tok == T::Hash;
        lx.next();
        if attribute { if lx.tok == T::LBracket { item::skip_group(&mut lx) } else { return None } }
    }
    if lx.tok == T::Pub { lx.next(); if lx.tok == T::LParen { item::skip_group(&mut lx) } }
    if lx.tok == T::OtherKw && item::text(&lx) == b"unsafe" { lx.next(); return matches!(lx.tok, T::Fn | T::Impl).then_some(false) }
    match lx.tok {
        T::Fn | T::Struct | T::Impl => Some(false),
        // `const { .. }` is a value.
        T::Const => { lx.next(); (lx.tok != T::LBrace).then_some(false) }
        T::ItemKw => match item::text(&lx) { b"use" => Some(true), b"enum" | b"trait" | b"type" | b"static" | b"mod" => Some(false), _ => None },
        _ => None,
    }
}

/// What attributes in a function say of the statements they stand before, as `Item::allows`: from where to where, the outer
/// ones first. The first is about all of it. `begin` gives the lexer at one of the places `found`.
fn allowed_in<'a>(s: &[u8], open: u32, allows: u16, found: &[(usize, u32)], begin: impl Fn((usize, u32)) -> Lexer<'a>) -> Vec<(u32, u32, u16)> {
    let mut all = vec![];
    let mut lx = begin((open as usize + 1, 0));
    let mut first = None;
    if matches!(lx.tok, T::Hash | T::InnerDoc) {
        let mut attrs = Attrs { allows, ..Attrs::default() };
        while lx.tok == T::InnerDoc || lx.tok == T::Hash && item::inner_attribute(&mut lx, &mut attrs) { if lx.tok == T::InnerDoc { lx.next() } }
        all.push((open, u32::MAX, attrs.allows));
        first = Some((lx.start as usize, 0));
    }
    for at in first.iter().chain(found).filter(|at| s.get(at.0) == Some(&b'#')) {
        let mut lx = begin(*at);
        if inner_item(&lx).is_some() { continue }
        let start = lx.start;
        let allows = all.iter().rfind(|a: &&(u32, u32, u16)| (a.0..a.1).contains(&start)).map_or(allows, |a| a.2);
        let mut attrs = Attrs { allows, ..Attrs::default() };
        while lx.tok == T::Hash && item::attribute(&mut lx, &mut vec![], &mut attrs) {}
        if attrs.allows != allows { all.push((start, statement_end(&mut lx), attrs.allows)) }
    }
    all
}
/// Where the statement ends that begins with the current token.
fn statement_end(lx: &mut Lexer) -> u32 {
    // What follows a block in this way belongs to it.
    if block_like(lx) && !matches!(lx.tok, T::Dot | T::Question) { return if matches!(lx.tok, T::Eof | T::Bad) { u32::MAX } else { lx.prev_end } }
    loop {
        match lx.tok {
            T::Eof | T::Bad => return u32::MAX,
            T::Semi => return lx.end,
            T::RParen | T::RBracket | T::RBrace => return lx.start,
            T::LParen | T::LBracket | T::LBrace => item::skip_group(lx),
            _ => lx.next(),
        }
    }
}
/// Skip an expression that ends with a block, if one begins here.
fn block_like(lx: &mut Lexer) -> bool {
    if lx.tok == T::Lifetime { lx.next(); if lx.tok == T::Colon { lx.next() } }
    match lx.tok {
        T::LBrace => {}
        T::Loop | T::Const => lx.next(),
        T::OtherKw if item::text(lx) == b"unsafe" => lx.next(),
        T::If | T::While | T::Match => { lx.next(); head(lx) }
        T::For => {
            while !matches!(lx.tok, T::In | T::Eof | T::Bad) { skip_one(lx) }
            lx.next();
            head(lx);
        }
        _ => return false,
    }
    item::skip_group(lx);
    while lx.tok == T::Else {
        lx.next();
        if lx.tok == T::If { lx.next(); head(lx) }
        item::skip_group(lx);
    }
    true
}
/// Skip what stands between an `if`, `while`, `match` or `in` and the block that this is about. A block may stand in
/// there too, but only where a value begins.
fn head(lx: &mut Lexer) {
    let mut begins = true;
    loop {
        match lx.tok {
            T::Eof | T::Bad => return,
            T::LBrace if !begins => return,
            T::LBrace | T::If | T::While | T::Match | T::For | T::Loop | T::Const | T::OtherKw | T::Lifetime => {
                let at = lx.start;
                if !block_like(lx) && lx.start == at { lx.next() }
                begins = false;
            }
            // A pattern.
            T::Let => { while !matches!(lx.tok, T::Eq | T::Eof | T::Bad) { skip_one(lx) } begins = true; lx.next() }
            // The parameters of a closure.
            T::Or if begins => { lx.next(); while !matches!(lx.tok, T::Or | T::Eof | T::Bad) { skip_one(lx) } lx.next() }
            T::Lt | T::Shl if begins => { skip_angles(lx); begins = false }
            T::PathSep => { lx.next(); if matches!(lx.tok, T::Lt | T::Shl) { skip_angles(lx) } begins = false }
            T::As => {
                lx.next();
                while matches!(lx.tok, T::And | T::AndAnd | T::Star | T::Const | T::Mut | T::Lifetime) { lx.next() }
                skip_one(lx);
                while lx.tok == T::PathSep { lx.next(); if lx.tok == T::Ident { lx.next() } }
                if matches!(lx.tok, T::Lt | T::Shl) { skip_angles(lx) }
                begins = false;
            }
            // `m!{ .. }`
            T::Not if !begins => { lx.next(); skip_one(lx) }
            T::AndAnd | T::OrOr | T::Not | T::Eq | T::Return | T::Mut => { begins = true; lx.next() }
            t => { begins = (T::Plus..=T::ShrEq).contains(&t); skip_one(lx) }
        }
    }
}
/// Skip a token, or a whole group.
fn skip_one(lx: &mut Lexer) {
    match lx.tok {
        T::LParen | T::LBracket | T::LBrace => item::skip_group(lx),
        T::Open => { lx.next(); while !matches!(lx.tok, T::Close | T::Eof | T::Bad) { skip_one(lx) } lx.next() }
        _ => lx.next(),
    }
}
/// Skip `<..>`.
fn skip_angles(lx: &mut Lexer) {
    let mut depth = 0i32;
    loop {
        depth += match lx.tok { T::Lt => 1, T::Shl => 2, T::Gt => -1, T::Shr => -2, T::Eof | T::Bad => return, _ => 0 };
        skip_one(lx);
        if depth <= 0 { return }
    }
}

/// The braces around each of these places, which come in their order, in the function whose body begins at `open`; none
/// where there are no others than those. One way through the text for all of them.
fn blocks_around(s: &[u8], open: usize, places: impl Iterator<Item = u32>) -> Vec<Option<(u32, u32)>> {
    let (mut around, mut pos) = (vec![(open, 0)], open + 1);
    let mut found = vec![];
    // Where each block of the way ends that is closed already, by where it begins.
    let mut ends = std::collections::HashMap::new();
    let mut waiting = 0;
    let mut go = |to: usize, all: bool, around: &mut Vec<(usize, u32)>, waiting: &mut u32| {
        while pos < to && (!all || *waiting > 0) {
            match s[pos] {
                b'{' => around.push((pos, 0)),
                b'}' => if let Some((from, asked)) = around.pop() && asked > 0 { *waiting -= asked; ends.insert(from as u32, pos as u32 + 1); },
                b'"' | b'\'' | b'/' => if let Some((p, _)) = skip_special(s, pos) { pos = p; continue },
                _ => {}
            }
            pos += 1;
        }
    };
    for at in places {
        go(at as usize, false, &mut around, &mut waiting);
        let inside = around.len() > 1;
        if inside && let Some(last) = around.last_mut() { last.1 += 1; waiting += 1; found.push(Some(last.0 as u32)) } else { found.push(None) }
    }
    go(s.len(), true, &mut around, &mut waiting);
    found.into_iter().map(|from| from.and_then(|from| Some((from, *ends.get(&from)?)))).collect()
}

/// The text of the function that stands for an `impl` block without any.
pub const NOTHING: &str = "fn nothing() {}";

/// Skip an unsupported item: to its `;`, or past its `{ .. }`.
fn recover_item(lx: &mut Lexer) {
    let mut to_semi = matches!(&lx.src[lx.start as usize..lx.end as usize], b"use" | b"const" | b"static" | b"type");
    let known = matches!(lx.tok, T::ItemKw | T::Ident | T::OtherKw);
    if !known { return recover(lx) }
    loop {
        lx.next();
        match lx.tok {
            T::Eof => return,
            T::Bad => return recover(lx),
            T::Fn => to_semi = false,
            T::Semi => return lx.next(),
            T::LBrace => {
                let (end, nl) = skip_body(lx.src, lx.pos, &mut vec![]);
                let Some(end) = end else { return lx.stop() };
                lx.nl += nl;
                lx.pos = end;
                if !to_semi { return lx.next() }
            }
            _ => {}
        }
    }
}

/// A fix that inserts text.
pub fn insert(at: u32, text: &str, description: &str) -> Fix {
    Fix { description: description.into(), start: at, end: at, replacement: text.into() }
}

#[test]
fn edit_in_one_body() {
    let check = |old: &str, new: &str, want: Option<usize>| {
        let mut before = scan(old, false).unwrap();
        let result = changed_body(old, new, &mut before);
        assert_eq!(result.as_ref().map(|(_, index)| *index), want.map(Some), "{old} -> {new}");
        if let Some((after, _)) = result { assert_eq!(after, scan(new, false).unwrap()) }
        else { assert_eq!(before, scan(old, false).unwrap()) }
    };
    let old = "/// λ\r\n#[inline(never)] fn f()->i32 { /* } */ 12 } fn main() {}";
    check(old, &old.replace("12", "13"), Some(0));
    check(old, &old.replace("12", "123"), None);
    check(old, &old.replace("12", "\n3"), None);
    check(old, &old.replace("12", "\t3"), None);
    check(old, &old.replace("12", "13").replace("main", "more"), None);
    check(old, &old.replace("i32", "u32"), None);
    check(old, &old.replace("*/", "  "), None);
    for (head, index) in [("fn f(){", 0), ("struct S;impl S{fn f(&self){", 1)] {
        let close = if index == 0 { "}" } else { "}}" };
        let text = format!("{head}let x=1;{close}\r\nfn g(){{}}\nfn main(){{}}");
        let added = text.replace("1", "123;\r\n/* λ */\nlet y=4");
        check(&text, &added, Some(index));
        check(&added, &text, Some(index));
        check(&text, &format!("{text} fn more(){{}}"), None);
    }
    for body in ["fn h(){}", "struct S;", "struct S; impl S {}", "use std::fmt;"] {
        let text = format!("fn main() {{ {body} let x = 1; }}");
        check(&text, &text.replace('1', "2"), None);
    }
    for text in ["fn main(){let x=\"1\";}", "fn main(){let x=r#\"1\"#;}"] {
        check(text, &text.replace("\"1\"", "\"1 "), None);
    }
    check("const fn f()->i32{1}", "const fn f()->i32{2}", None);
    for text in [
        "fn f<T>(){let x=1;}",
        "mod m {fn f(){let x=1;}}",
        "trait T{fn f(){let x=1;}}",
        "struct S; trait T{fn f(&self);} impl T for S{fn f(&self){let x=1;}}",
        "fn f(){let x=1;}\n#[derive(Clone)] struct S; enum E{V} const N:i32=4; type A=u8; fn g<T>(x:T){} use std::fmt;",
    ] {
        let new = text.replace('1', "3;\nlet y=4");
        let mut old = scan(text, false).unwrap();
        let (updated, index) = changed_body(text, &new, &mut old).unwrap();
        assert_eq!(updated, scan(&new, false).unwrap());
        if index.is_none() { assert_eq!(old, scan(text, false).unwrap()) }
    }
}
