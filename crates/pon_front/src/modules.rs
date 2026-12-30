//! The modules of a file: what a name means in each of them, and from where it can be seen.
//!
//! An item in a module is called by its whole path from the root of the file, joined by a character that
//! no name can contain: the function `area` of `Circle` in `mod shapes` is `shapes›Circle::area`. So for
//! everything that comes after this, a module is only the first part of a name.
//!
//! Rust keeps the names of types apart from those of values, so the table is keyed by the name and its `Space`, and whoever
//! looks something up says which one is meant. A block that has items or a `use` in it is a module without a name: what
//! is not found there is looked up in what stands around it.
//!
//! `scan` reads a file with modules twice: once to learn the names, and once to say with them what the
//! declarations mean. The names in bodies are looked up when those are checked.
use crate::names::{self, Import};
use crate::written::TraitRef;
use crate::{Item, Map, Set, Sig, Type, diag};
use pon_ir::Diag;
use std::borrow::Cow;
use std::sync::Arc;

/// What stands between the modules and the name of an item.
pub const SEP: char = '›';
/// Two functions may each have an item of one name. Where that is so in a file, every item in a block stands behind the name of
/// its function, this, and a number, as if the block were a module: `f²1›Name`. Only its whole name says that.
pub const BLOCK: char = '²';
/// A crate other than that of the first file is a module without one around it. It is called as its package calls it, then this, and
/// a number if there are several of one name: `dep¹›Name`. Its root is `up` of itself, as is that of the first file.
pub const CRATE: char = '¹';
/// Seen from everywhere.
pub const PUBLIC: u16 = u16::MAX;
/// Where a text stands that was read elsewhere, and in which every name begins at the root.
pub const NOWHERE: u16 = u16::MAX - 1;
/// The item of a file that holds this table.
pub const ITEM: &str = "#modules";

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Modules {
    /// The modules, and after them the blocks, of which `blocks` is the first.
    pub list: Vec<Module>,
    pub blocks: u16,
    /// The items that do not stand in the module that their name begins with.
    pub homes: Vec<(Box<str>, u16)>,
    /// Those that stand in a block, and that. Like others they are named after the module around it.
    pub inside: Vec<(Box<str>, u16)>,
    /// What an `impl` has that is not seen everywhere, and from where it is.
    pub hidden: Vec<(Box<str>, u16)>,
    /// The numbers of all in `list`, in the order of their paths.
    pub order: Vec<u16>,
    /// All that the name of a type may mean of which several `*` bring different things: the module, the name, and one of them.
    pub unclear: Vec<(u16, Arc<str>, Arc<str>)>,
    /// What the crates call each other: the root of one, a name, and the root of the other. In order.
    pub crates: Vec<(u16, Arc<str>, u16)>,
    pub index: Index,
    /// Is all of it known, also `hidden`?
    pub whole: bool,
}
/// Where each name stands: its hash, the module, and its first place in the names there plus one, or 0. Each local variable
/// is looked up here too, and nearly all of those are not found at the first look. It says nothing that the names do not.
#[derive(Clone, Debug, Default)]
pub struct Index(Vec<(u32, u16, u32)>);
impl PartialEq for Index { fn eq(&self, _: &Index) -> bool { true } }
impl Eq for Index {}
impl std::hash::Hash for Index { fn hash<H: std::hash::Hasher>(&self, _: &mut H) {} }
impl Index {
    fn new(list: &[Module]) -> Index {
        let count: usize = list.iter().map(|m| m.names.len()).sum();
        let mut slots = vec![(0, 0, 0); (count * 2).next_power_of_two().max(16)];
        for (m, of) in list.iter().enumerate() {
            for (i, n) in of.names.iter().enumerate().filter(|(i, n)| *i == 0 || of.names[i - 1].name != n.name) {
                let hash = crate::lex::hash(n.name.as_bytes());
                let mut at = Index::from(hash, m as u16) & (slots.len() - 1);
                while slots[at].2 != 0 { at = (at + 1) & (slots.len() - 1) }
                slots[at] = (hash, m as u16, i as u32 + 1);
            }
        }
        Index(slots)
    }
    fn from(hash: u32, m: u16) -> usize { hash.wrapping_add((m as u32).wrapping_mul(0x9E37_79B1)) as usize }
    /// Where the first of this name stands in the module.
    #[inline]
    fn find(&self, list: &[Module], hash: u32, m: u16, name: &str) -> Option<usize> {
        let mut at = Index::from(hash, m) & (self.0.len() - 1);
        loop {
            let s = self.0[at];
            if s.2 == 0 { return None }
            if (s.0, s.1) == (hash, m) && *list[m as usize].names[s.2 as usize - 1].name == *name { return Some(s.2 as usize - 1) }
            at = (at + 1) & (self.0.len() - 1);
        }
    }
}
/// `path`: as in the names of its items. For a block it is that of its function, `#`, and its number there, and it begins
/// `at` bytes after that. `up`: the module or block around it. The names are in order.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Module { pub path: Box<str>, pub up: u16, pub at: u32, pub names: Vec<Name> }
/// What a name can be. Modules, structs, enums, traits and aliases are types; functions and constants are values. So
/// is what makes a struct like `struct Name(..)` or `struct Name;`, wherever its fields can be seen. A variant is both.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Space { Type, Value }
pub const SPACES: [Space; 2] = [Space::Type, Space::Value];
/// Something that a name means. `seen`: the module in and below which it is known. `star`: a `*` brought
/// it, so that others hide it. `vague`: several did, and it is not the same. `by`: which `*` was the first, and the step in
/// which it last changed and that in which it came. `late`: for rustc one of them only comes when its `#[derive(..)]` is worked out, so another may be
/// the first there. Both only while the table is made.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Name { pub name: Arc<str>, pub space: Space, pub is: Is, pub seen: u16, pub star: bool, pub vague: bool, pub late: bool, pub by: (u32, u32, u32) }
pub const NOBODY: (u32, u32, u32) = (u32::MAX, 0, 0);
/// The name of an item or a path in the library, or a module.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Is { Item(Arc<str>), Module(u16) }

thread_local! { /** Which `home` asked for which name of an `impl` where, see `Modules::asks`. */ pub static ASKED: std::cell::RefCell<Vec<(u16, Box<str>, (u32, u32))>> = const { std::cell::RefCell::new(vec![]) }; }

/// Why a path leads nowhere.
#[derive(Clone, Debug)]
pub enum Wrong { Unknown, Private(String), Vague(String), /** Only while the table is made: a `use` may still bring it. */ Later }

/// The crate that a module or an item is in, as it is called in all names. Empty for that of the first file.
pub fn crate_in(name: &str) -> &str { let first = name.split(SEP).next().unwrap_or(""); if first.contains(CRATE) { first } else { "" } }
/// The name of an item without the modules around it.
pub fn short(name: &str) -> &str { name.rfind(SEP).map_or(name, |i| &name[i + SEP.len_utf8()..]) }
/// The name of an item as a program writes it, from the root on.
pub fn path(name: &str) -> String {
    let mut out = name.replace(SEP, "::");
    while let Some(i) = out.find([BLOCK, CRATE]) {
        let n = out[i + BLOCK.len_utf8()..].bytes().take_while(u8::is_ascii_digit).count();
        out.replace_range(i..i + BLOCK.len_utf8() + n, "");
    }
    out
}
/// A message in which names are as short as they can be without two different ones looking the same.
pub fn shown(m: &str) -> Cow<'_, str> {
    if !m.contains(SEP) { return m.into() }
    let outside = |c: char| c != '_' && c != SEP && !c.is_alphanumeric();
    // The last `n` parts of a name.
    fn end(name: &str, n: usize) -> &str { name.rmatch_indices(SEP).nth(n - 1).map_or(name, |(i, _)| &name[i + SEP.len_utf8()..]) }
    let mut out = String::with_capacity(m.len());
    for piece in m.split_inclusive(outside) {
        let name = piece.trim_end_matches(outside);
        let alike = |n: usize| m.split(outside).any(|o| o != name && end(o, n) == end(name, n));
        let parts = (1..name.matches(SEP).count() + 1).find(|&n| !alike(n));
        out += &path(parts.map_or(name, |n| end(name, n)));
        out += &piece[name.len()..];
    }
    out.into()
}

type Waits<'w> = Option<&'w dyn Fn(u16, &str, Space) -> bool>;
impl Modules {
    /// Is `home` the module `at`, or below it?
    pub fn sees(&self, mut home: u16, at: u16) -> bool {
        if at == PUBLIC || home == NOWHERE { return true }
        loop {
            if home == at { return true }
            let up = self.list[home as usize].up;
            if home == up { return false }
            home = up;
        }
    }
    /// The module around all in its crate.
    pub fn root(&self, mut m: u16) -> u16 { while m != NOWHERE && self.list[m as usize].up != m { m = self.list[m as usize].up } if m == NOWHERE { 0 } else { m } }
    /// The crate that this name means in the one of `home`.
    pub fn crate_of(&self, home: u16, name: &str) -> Option<u16> {
        if self.crates.is_empty() { return None }
        // Macros write it as it is called in the names of items.
        if name.contains(CRATE) { return self.crates.iter().map(|c| c.2).find(|&m| *self.list[m as usize].path == *name) }
        let root = self.root(home);
        self.crates.binary_search_by(|c| (c.0, &*c.1).cmp(&(root, name))).ok().map(|i| self.crates[i].2)
    }
    /// The module in which an item stands, or in which its `impl` does.
    pub fn home_of(&self, name: &str) -> u16 {
        let find = |n: &str| self.homes.binary_search_by(|h| (*h.0).cmp(n)).ok().map(|i| self.homes[i].1);
        if let Some(h) = find(name).or_else(|| find(crate::owner(name))) { return h }
        let mut of = name;
        loop {
            of = of.rfind(SEP).map_or("", |i| &of[..i]);
            if !short(of).contains(BLOCK) { return self.numbered(of).unwrap_or(0) }
        }
    }
    /// The module or block that the text of an item stands in.
    pub fn stands(&self, name: &str) -> u16 {
        let find = |n: &str| self.inside.binary_search_by(|h| (*h.0).cmp(n)).ok().map(|i| self.inside[i].1);
        find(name).unwrap_or_else(|| self.home_of(name))
    }
    /// The blocks in this function, and how far behind its beginning they begin.
    pub fn blocks_in(&self, name: &str) -> Vec<(u32, u16)> {
        if self.list.len() == self.blocks as usize { return vec![] }
        let begins = format!("{name}#");
        let from = self.order.partition_point(|&m| *self.list[m as usize].path < *begins);
        self.order[from..].iter().map(|&m| (&self.list[m as usize], m)).take_while(|m| m.0.path.starts_with(&begins)).map(|(b, m)| (b.at, m)).collect()
    }
    fn is_block(&self, m: u16) -> bool { m >= self.blocks && m < NOWHERE }
    /// The module that this is in, if it is a block.
    pub fn module(&self, mut m: u16) -> u16 { while self.is_block(m) { m = self.list[m as usize].up } if m == NOWHERE { 0 } else { m } }
    /// So many modules further out than the one that this is or is in.
    pub fn further_out(&self, m: u16, by: u8) -> u16 {
        let mut m = self.module(m);
        for _ in 0..by {
            let up = self.module(self.list[m as usize].up);
            if up == m { break }
            m = up;
        }
        m
    }
    fn numbered(&self, path: &str) -> Option<u16> { self.order.binary_search_by(|&m| (*self.list[m as usize].path).cmp(path)).ok().map(|i| self.order[i]) }
    /// From where a function or constant of an `impl` can be seen.
    /// While the file is read, that is not known yet. Then it is asked again at the end, and this is true.
    pub fn asks(&self, home: u16, name: &str, at: (u32, u32)) -> bool {
        if self.whole || !name.contains("::") { return false }
        ASKED.with_borrow_mut(|a| a.push((home, name.into(), at)));
        true
    }
    pub fn hides(&self, home: u16, name: &str) -> bool {
        self.hidden.binary_search_by(|h| (*h.0).cmp(name)).is_ok_and(|i| !self.sees(home, self.hidden[i].1))
    }
    pub fn named(&self, m: u16, name: &str, space: Space) -> Option<&Name> { self.named_as(m, name, crate::lex::hash(name.as_bytes()), space) }
    fn named_as(&self, m: u16, name: &str, hash: u32, space: Space) -> Option<&Name> {
        let list = &self.list[m as usize].names;
        // As long as the table grows there is no index.
        let from = if self.index.0.is_empty() { list.partition_point(|n| *n.name < *name) } else { self.index.find(&self.list, hash, m, name)? };
        list[from..].iter().take_while(|n| *n.name == *name).find(|n| n.space == space)
    }
    /// The same there or in what is around that, up to the module.
    fn known(&self, mut m: u16, name: &str, space: Space) -> Option<&Name> {
        let hash = crate::lex::hash(name.as_bytes());
        loop {
            if let found @ Some(_) = self.named_as(m, name, hash, space) { return found }
            if !self.is_block(m) { return None }
            m = self.list[m as usize].up;
        }
    }
    /// The module that a path begins with, if it says so, and the rest of it.
    fn begin<'p>(&self, home: u16, path: &'p str) -> Result<(Option<u16>, &'p str), Wrong> {
        let here = self.module(home);
        // `::name` is a crate, whatever else has this name.
        if let Some(path) = path.strip_prefix("::") {
            let (first, more) = names::cut(path).unwrap_or((path, ""));
            return self.crate_of(home, first).map(|c| (Some(c), more)).ok_or(Wrong::Unknown);
        }
        let (mut at, mut rest) = (None, path);
        loop {
            let (first, more) = names::cut(rest).unwrap_or((rest, ""));
            at = Some(match (first, at) {
                ("crate", None) => self.root(here),
                ("self", None) => here,
                ("super", _) => { let m = at.unwrap_or(here); let up = self.list[m as usize].up; if up == m { return Err(Wrong::Unknown) } self.module(up) }
                _ => return Ok((at, rest)),
            });
            rest = more;
        }
    }
    /// What a path that is written in `home` leads to: an item, with what comes after it, or a module.
    pub fn find(&self, home: u16, path: &str, space: Space) -> Result<Is, Wrong> { self.found(home, home, path, space, None).map(|f| f.0) }
    /// The same, with from where the last name of the path is seen, unless it is part of the item before it. `from`: where
    /// the first one is looked up. `waits`, while the table is made: may what a `*` brings there with this name still be hidden?
    fn found(&self, home: u16, from: u16, path: &str, space: Space, waits: Waits) -> Result<(Is, Option<u16>), Wrong> {
        // There all names are whole, and those of items in blocks begin with `self`; see `everywhere`.
        if home == NOWHERE && let Some(rest) = path.strip_prefix("self::") {
            let tail = |i: &(Box<str>, u16)| rest.strip_prefix(&*self::path(&i.0)).filter(|r| r.is_empty() || r.starts_with("::")).map(|r| format!("{}{r}", i.0));
            if let Some(is) = self.inside.iter().find_map(tail) { return Ok((Is::Item(is.into()), None)) }
        }
        let (mut at, mut rest) = self.begin(home, path)?;
        if rest.is_empty() { return at.map(|m| (Is::Module(m), Some(PUBLIC))).ok_or(Wrong::Unknown) }
        loop {
            let (first, more) = names::cut(rest).map_or((rest, None), |(a, b)| (a, Some(b)));
            let space = if more.is_some() { Space::Type } else { space };
            let from = if from == NOWHERE { 0 } else { from };
            if let Some(waits) = waits {
                // What is written out in a block hides what is further out, also before it is known. What a `*` there may bring does not.
                let later = |m: u16| self.named(m, first, space).is_none_or(|n| n.star) && waits(m, first, space);
                let is_later = match at { Some(m) => later(m), None => { let mut at = self.around(from); loop { match at.next() { None => break false, Some(m) if later(m) => break true, Some(m) if self.named(m, first, space).is_some() => break false, _ => {} } } } };
                if is_later { return Err(Wrong::Later) }
            }
            let Some(found) = (match at { Some(m) => self.named(m, first, space), None => self.known(from, first, space) }) else {
                if at.is_none() && let Some(root) = self.crate_of(home, first) {
                    let Some(more) = more else { return if space == Space::Type { Ok((Is::Module(root), Some(PUBLIC))) } else { Err(Wrong::Unknown) } };
                    (at, rest) = (Some(root), more);
                    continue;
                }
                if at.is_some() || !matches!(first, "std" | "core") { return Err(Wrong::Unknown) }
                return Ok((Is::Item(more.map_or("std".into(), |r| names::join(first, r)).into()), Some(PUBLIC)));
            };
            if !self.sees(home, found.seen) { return Err(Wrong::Private(first.into())) }
            if found.vague { return Err(Wrong::Vague(first.into())) }
            match (&found.is, more) {
                (Is::Module(m), Some(more)) => (at, rest) = (Some(*m), more),
                (is, None) => return Ok((is.clone(), Some(found.seen))),
                (Is::Item(is), Some(more)) => return Ok((Is::Item(names::join(is, more).into()), None)),
            }
        }
    }
    /// What an item can be called at `NOWHERE`.
    pub fn everywhere(&self, item: &str) -> String {
        if item.contains([BLOCK, CRATE]) { return item.into() }
        let own = item.split("::").next().unwrap_or("");
        format!("{}{}", if self.inside.binary_search_by(|i| (*i.0).cmp(own)).is_ok() { "self::" } else { "crate::" }, path(item))
    }
    /// The whole name of what a path means that is written in `home`. One that means nothing gets a name that
    /// nothing has, from which `explain` can say why. If it means something only in the other space, that is what
    /// it gives: whoever asked sees from its declaration that it is none of what is wanted.
    pub fn real<'n>(&self, home: u16, path: &'n str, space: Space) -> Cow<'n, str> {
        if path.contains(SEP) || path.starts_with(['<', '#', '{']) || path.starts_with("::") { return path.into() }
        if path.starts_with("std::") { return names::plain(path).into() }
        let wrong = match self.find(home, path, space) {
            Ok(Is::Item(is)) => { let s = names::plain(&is); return s.to_string().into() }
            Ok(Is::Module(_)) => return format!("?module{SEP}{path}").into(),
            Err(e) => e,
        };
        let first = names::cut(path).map_or(path, |p| p.0);
        if let Wrong::Vague(name) = wrong { return format!("?vague{SEP}{name}").into() }
        if matches!(wrong, Wrong::Unknown) {
            if is_built_in(first) { return path.into() }
            // It means what it does everywhere, whatever the root of the file has of this name.
            if self.module(home) != 0 && names::is_prelude(first) && let Some(whole) = names::item_of(first) { return format!("{whole}{}", &path[first.len()..]).into() }
        }
        match self.find(home, path, if space == Space::Type { Space::Value } else { Space::Type }) {
            Ok(Is::Module(_)) => return format!("?module{SEP}{path}").into(),
            // A tuple struct is both, and only one of them is seen here: the type without what makes it, or the other way round.
            Ok(Is::Item(is)) if self.named(self.stands(&is), short(&is), space).is_some_and(|n| n.is == Is::Item(is.clone())) => if space == Space::Value { return format!("?closed{SEP}{}", crate::written::last(path)).into() },
            // Of a variant with a value only the type is seen here: something private has its name as a value.
            Ok(Is::Item(is)) if space == Space::Value && if is_library(&is) { names::is_in(&is, space) } else { is.contains("::") } => {}
            Ok(Is::Item(is)) => return names::plain(&is).to_string().into(),
            Err(_) => {}
        }
        if let Wrong::Private(name) = wrong { return format!("?private{SEP}{name}").into() }
        let own = |i: &(Box<str>, u16)| *i.0 == *first;
        if self.module(home) == 0 && !matches!(first, "crate" | "self" | "super") && !self.inside.iter().any(own) { return path.into() }
        format!("?{SEP}{path}").into()
    }
    /// Can the functions of this trait be called as methods in `home`? `is` says whether a name means it.
    pub fn brings(&self, home: u16, is: impl Fn(&str) -> bool) -> bool {
        self.around(home).any(|m| self.list[m as usize].names.iter().any(|n| n.space == Space::Type && !n.vague && matches!(&n.is, Is::Item(i) if is(i))))
    }
    /// Does rustc bring one here of which `is` holds, or another of the same name? It takes the first that it finds, and warns.
    pub fn may_bring(&self, home: u16, is: impl Fn(&str) -> bool) -> bool { !self.unclear.is_empty() && self.around(home).any(|m| self.unclear.iter().any(|u| u.0 == m && is(&u.2))) }
    /// The names of the functions around it, from the inner ones on. A module can stand in one too.
    pub fn functions(&self, home: u16) -> impl Iterator<Item = &str> {
        let all = std::iter::successors(Some(if home == NOWHERE { 0 } else { home }), |&m| { let up = self.list[m as usize].up; (m != up).then_some(up) });
        all.filter_map(|m| self.list[m as usize].path.rsplit_once('#')).map(|b| b.0)
    }
    /// This block and those around it, up to the module.
    fn around(&self, home: u16) -> impl Iterator<Item = u16> { std::iter::successors(Some(if home == NOWHERE { 0 } else { home }), |&m| self.is_block(m).then(|| self.list[m as usize].up)) }
    /// All that a `*` after a module brings to `home`.
    pub fn all(&self, home: u16, of: u16) -> impl Iterator<Item = &Name> { self.list[of as usize].names.iter().filter(move |n| self.sees(home, n.seen)) }
}
/// What means something else in one table than in another.
#[derive(Default, Debug)]
pub struct Renamed {
    /// Names that some module has, or has not, or with another meaning, and functions of an `impl` seen from elsewhere now.
    pub names: Vec<Arc<str>>,
    /// What those names mean in one of the tables.
    pub means: Vec<Arc<str>>,
    /// Items that stand in another module now, or blocks that do.
    pub moved: Vec<Box<str>>,
}
impl Modules {
    /// Whoever writes none of these names, and calls no function of a trait among them, finds the same in both tables:
    /// a path is looked up word by word, and `brings` looks for traits alone. The numbers of modules may be others.
    pub fn renamed(&self, other: &Modules) -> Renamed {
        let mut out = Renamed::default();
        // The number that each module of `self` has in `other`.
        let to: Vec<Option<u16>> = if self.list.len() == other.list.len() && self.list.iter().zip(&other.list).all(|(a, b)| a.path == b.path) { (0..self.list.len() as u16).map(Some).collect() }
            else { self.list.iter().map(|m| other.numbered(&m.path)).collect() };
        let place = |a: u16, b: u16| a == b && a >= NOWHERE || a < NOWHERE && b < NOWHERE && to[a as usize] == Some(b);
        let same = |a: &Name, b: &Name| a.space == b.space && a.star == b.star && a.vague == b.vague && place(a.seen, b.seen) && match (&a.is, &b.is) {
            (Is::Item(a), Is::Item(b)) => a == b, (Is::Module(a), Is::Module(b)) => place(*a, *b), _ => false };
        fn all(m: &Module, out: &mut Renamed) { for n in &m.names { out.names.push(n.name.clone()); if let Is::Item(i) = &n.is { out.means.push(i.clone()) } } }
        // What stands in a module that only one of them has is new itself, but not what stands in a block.
        for m in other.list.iter().skip(other.blocks as usize).filter(|m| self.numbered(&m.path).is_none()) { all(m, &mut out) }
        for (k, (m, to)) in self.list.iter().zip(&to).enumerate() {
            let Some(to) = to.filter(|t| place(m.up, other.list[*t as usize].up)) else { if self.is_block(k as u16) { all(m, &mut out) } continue };
            let to = &to;
            let (mut a, mut b) = (&m.names[..], &other.list[*to as usize].names[..]);
            while let Some(name) = [a.first(), b.first()].into_iter().flatten().map(|n| &n.name).min() {
                let ends = |l: &[Name]| l.iter().take_while(|n| n.name == *name).count();
                let (x, y) = (a.split_at(ends(a)), b.split_at(ends(b)));
                if x.0.len() != y.0.len() || !x.0.iter().zip(y.0).all(|(a, b)| same(a, b)) {
                    out.names.push(name.clone());
                    out.means.extend(x.0.iter().chain(y.0).filter_map(|n| match &n.is { Is::Item(i) => Some(i.clone()), Is::Module(_) => None }));
                }
                (a, b) = (x.1, y.1);
            }
        }
        let differ = |a: &[(Box<str>, u16)], b: &[(Box<str>, u16)], out: &mut Vec<Box<str>>| {
            let (mut i, mut j) = (0, 0);
            while i < a.len() || j < b.len() {
                let order = match (a.get(i), b.get(j)) { (Some(a), Some(b)) => a.0.cmp(&b.0), (Some(_), None) => std::cmp::Ordering::Less, _ => std::cmp::Ordering::Greater };
                if order.is_eq() && place(a[i].1, b[j].1) { (i, j) = (i + 1, j + 1); continue }
                out.push(if order.is_le() { a[i].0.clone() } else { b[j].0.clone() });
                (i, j) = (i + order.is_le() as usize, j + order.is_ge() as usize);
            }
        };
        // Crates that are called otherwise somewhere now.
        let calls = |of: &Modules| -> Vec<(Box<str>, Arc<str>, Box<str>)> { of.crates.iter().map(|c| (of.list[c.0 as usize].path.clone(), c.1.clone(), of.list[c.2 as usize].path.clone())).collect() };
        if !(self.crates.is_empty() && other.crates.is_empty()) {
            let (a, b) = (calls(self), calls(other));
            out.names.extend(a.iter().filter(|c| !b.contains(c)).chain(b.iter().filter(|c| !a.contains(c))).map(|c| c.1.clone()));
        }
        let mut hidden = vec![];
        differ(&self.hidden, &other.hidden, &mut hidden);
        out.names.extend(hidden.iter().map(|h| crate::written::last(h).into()));
        differ(&self.homes, &other.homes, &mut out.moved);
        differ(&self.inside, &other.inside, &mut out.moved);
        for (a, b, to) in [(self, other, Some(&to)), (other, self, None)] {
            if a.unclear == b.unclear && to.is_none_or(|to| to.iter().enumerate().all(|(i, t)| *t == Some(i as u16))) { continue }
            let there: Set<(&str, &str, &str)> = b.unclear.iter().map(|u| (&*b.list[u.0 as usize].path, &*u.1, &*u.2)).collect();
            for u in a.unclear.iter().filter(|u| !there.contains(&(&*a.list[u.0 as usize].path, &*u.1, &*u.2))) { out.names.push(u.1.clone()); out.means.push(u.2.clone()) }
        }
        for list in [&mut out.names, &mut out.means] { list.sort_unstable(); list.dedup() }
        out
    }
    /// The names that something has in any module.
    pub fn names_of<'a>(&'a self, item: &'a str) -> impl Iterator<Item = &'a str> { self.list.iter().flat_map(|m| &m.names).filter(move |n| matches!(&n.is, Is::Item(i) if **i == *item)).map(|n| &*n.name) }
}
/// The item that a type is named after.
pub fn name_in(t: &Type) -> Option<&str> {
    match t { Type::Named(n) => Some(n), Type::Of(o) => Some(&o.name), Type::Dyn(d) => Some(&d.0.name), _ => None }
}
/// Names that the compiler itself knows.
pub fn is_built_in(name: &str) -> bool {
    crate::item::prim(name.as_bytes()).is_some() || matches!(name, "String" | "str" | "Vec" | "Option" | "Result" | "Some" | "None" | "Ok" | "Err" | "Self")
}

const PRIVATE: &str = "is private: only the module that it stands in, and those in that, can use it; write `pub` before it";
pub fn private(name: &str, at: (u32, u32)) -> Diag { diag("private", at.0, at.1, format!("`{name}` {PRIVATE}")) }

/// Say it if an error comes from a name that is not known in its module, and leave the modules out of all names.
pub fn explain(mut diags: Vec<Diag>) -> Vec<Diag> {
    for d in &mut diags {
        if !d.message.contains(SEP) && d.fix.as_ref().is_none_or(|f| !f.replacement.contains(SEP)) { continue }
        for (mark, code, say) in [("?private", "private", PRIVATE),
            ("?vague", "ambiguous", "is brought in by more than one `*`; write out in the `use` which one is meant"), ("?module", "not-a-value", "is a module"),
            ("?closed", "private", "has private fields, so only modules that see them all can make one or take it apart, and only by a name that it has there")] {
            if let Some((_, rest)) = d.message.split_once(&format!("{mark}{SEP}")) {
                let name = rest.split(|c: char| c != '_' && !c.is_alphanumeric()).next().unwrap_or("");
                (d.message, d.code, d.fix) = (format!("`{name}` {say}"), code, None);
                break;
            }
        }
        d.message = shown(&d.message.replace(&format!("?{SEP}"), "")).into_owned();
        // What has a better name may stand in another module.
        if d.fix.as_ref().is_some_and(|f| f.replacement.contains(SEP) || f.description.contains(SEP)) { d.fix = None }
    }
    diags
}

/// What the first reading of a file finds. The blocks have numbers from `BLOCKS` on there.
#[derive(Clone, Default)]
pub struct Draft {
    /// The path of a module, that around it or the block, from where it is seen, and its name.
    pub modules: Vec<(String, u16, u16, String)>,
    /// What is around each block.
    pub blocks: Vec<u16>,
    pub items: Vec<Own>,
    pub imports: Vec<Brought>,
    /// The paths of the modules.
    pub known: Set<String>,
    /// As in `Modules`.
    pub crates: Vec<(u16, Arc<str>, u16)>,
}
pub const BLOCKS: u16 = 0x8000;
/// An item in `home`, with its short and its whole name, and from where it is seen as a type and as a value.
#[derive(Clone, PartialEq)]
pub struct Own { pub home: u16, name: Arc<str>, whole: Arc<str>, pub seen: [Option<u16>; 2] }
impl Own {
    /// `home`: the module or block that it stands in. `made`: from where all of its fields are seen too, if it is a struct.
    pub fn new(home: u16, name: &str, whole: &str, sig: &Sig, seen: u16, made: u16) -> Own {
        let seen = if home >= BLOCKS { home } else { seen };
        let value = match sig {
            Sig::Fn(_) | Sig::Const(_) => Some(seen),
            Sig::Struct(s) if s.variants.is_none() && s.form != crate::Form::Named => Some(if home < BLOCKS { made } else { seen }),
            _ => None,
        };
        Own { home, name: name.into(), whole: whole.into(), seen: [(!matches!(sig, Sig::Fn(_) | Sig::Const(_))).then_some(seen), value] }
    }
}
/// What a `use` brings to the module or block `home`. `seen`: as in `Name`. `testing`: only for tests.
#[derive(Clone)]
pub struct Brought { pub home: u16, pub is: Import, pub seen: u16, pub testing: bool }
/// Others than tests ask for something that is there only for them.
pub fn only_for_tests(item: &Item, at: (u32, u32)) -> Diag {
    diag("only-for-tests", at.0, at.1, format!("`{}` is there only for tests, because of `#[{}]`, so only tests can use it", short(&item.name), if item.is_test { "test" } else { "cfg(test)" }))
}
/// The names that a `use` may still bring to a module that has a `*` too. What the `*` brings is hidden by them, so
/// until it is known whether there is such a thing nobody finds it, and no other `*` passes it on. That is what rustc does.
struct Open<'a> {
    imports: &'a [Brought],
    /// Is this something of that space?
    is_in: &'a dyn Fn(&Is, Space) -> bool,
    /// The imports that write out this name in this module, and those with a `*`.
    named: Map<(u16, &'a str), Vec<usize>>,
    stars: Map<u16, Vec<usize>>,
    /// May this import still bring a type, a value?
    open: Vec<[bool; 2]>,
    /// Has it brought one?
    found: Vec<bool>,
    /// Is it a `*`, and is there what that brings?
    there: Vec<bool>,
    /// Does it matter what is known when?
    rounds: bool,
}
/// The import that asks, which does not wait for itself, what it asks on the way there, and how long that has taken.
struct Asks { by: usize, busy: Vec<(u16, Box<str>)>, steps: u32 }
impl Asks { fn new(by: usize) -> Asks { Asks { by, busy: vec![], steps: 0 } } }
impl<'a> Open<'a> {
    fn new(imports: &'a [Brought], starred: impl Fn(&Import) -> bool, is_block: impl Fn(u16) -> bool, is_in: &'a dyn Fn(&Is, Space) -> bool) -> Open<'a> {
        let (mut stars, mut named): (Map<u16, Vec<usize>>, Map<(u16, &str), Vec<usize>>) = Default::default();
        for (k, b) in imports.iter().enumerate() { if starred(&b.is) { stars.entry(b.home).or_default().push(k) } }
        // In a block, a `use` can also begin with what another one brings, which hides what is further out.
        let inner = || {
            let all: Vec<&Brought> = imports.iter().filter(|b| is_block(b.home)).collect();
            let mut names: Map<&str, usize> = Map::default();
            for b in &all { *names.entry(&b.is.name).or_default() += 1 }
            all.iter().any(|b| names::cut(&b.is.path).is_some_and(|p| names.get(p.0).is_some_and(|&n| n > (*p.0 == *b.is.name) as usize)))
        };
        let rounds = !stars.is_empty() || inner();
        let mut open = vec![[false; 2]; if rounds { imports.len() } else { 0 }];
        if rounds {
            for (k, b) in imports.iter().enumerate().filter(|(_, b)| !starred(&b.is)) {
                if !matches!(&*b.is.name, "_" | names::NOTHING) { named.entry((b.home, &b.is.name)).or_default().push(k) }
                open[k] = [true, !b.is.itself];
            }
        }
        Open { imports, is_in, named, stars, found: vec![false; open.len()], there: vec![false; open.len()], open, rounds }
    }
    fn is_open(&self, m: u16, name: &str, space: Space) -> bool { !self.named.is_empty() && self.named.get(&(m, name)).is_some_and(|l| l.iter().any(|&k| self.open[k][space as usize])) }
    /// Can one of them, which is seen from `home`, still bring this to `m`?
    fn waits(&self, all: &Modules, home: u16, m: u16, name: &str, space: Space, asks: &mut Asks) -> bool {
        if !self.is_open(m, name, space) { return false }
        asks.busy.push((m, name.into()));
        let star = all.named(m, name, space).is_some();
        let waits = self.named[&(m, name)].iter().any(|&k| {
            let Brought { is: i, seen, .. } = &self.imports[k];
            if !self.open[k][space as usize] || asks.by == k || !all.sees(home, *seen) { return false }
            // For one with a new name rustc does not look where that leads.
            crate::written::last(&i.path) != &*i.name && (star || !self.found[k]) || self.comes(all, k, space, asks)
        });
        asks.busy.pop();
        waits
    }
    /// Can the import `k` still find something?
    fn comes(&self, all: &Modules, k: usize, space: Space, asks: &mut Asks) -> bool {
        // Nobody writes that. To wait is never wrong, it can only end with a report.
        asks.steps += 1;
        if asks.busy.len() > 60 || asks.steps > 1000 { return true }
        let Brought { home, is: i, .. } = &self.imports[k];
        let from = if all.is_block(*home) && names::cut(&i.path).is_some_and(|p| *p.0 == *i.name) { all.list[*home as usize].up } else { *home };
        match i.path.rsplit_once("::") {
            // A crate is there from the beginning.
            Some(("", _)) => false,
            None => all.around(from).any(|m| self.comes_to(all, (*home, *home), m, &i.path, space, asks)),
            Some((of, name)) => {
                // As long as it is open what the path begins with, all is.
                let more = std::cell::RefCell::new(Asks { by: k, busy: asks.busy.clone(), steps: asks.steps });
                let found = all.found(*home, from, of, Space::Type, Some(&|m, name, space| self.waits(all, *home, m, name, space, &mut more.borrow_mut())));
                asks.steps = more.into_inner().steps;
                match found {
                    Ok((Is::Module(m), _)) => self.comes_to(all, (*home, *home), m, name, space, asks),
                    // A variant, or something in the library.
                    Ok((Is::Item(of), _)) => (self.is_in)(&Is::Item(names::join(&of, name).into()), space),
                    Err(_) => true,
                }
            }
        }
    }
    /// The same for a name in the module `m`, asked from `home`, for the `*` in `star` if that is another one: both must see it,
    /// and every `*` on the way there only `home`. It does not come from where it is asked for already.
    fn comes_to(&self, all: &Modules, (home, star): (u16, u16), m: u16, name: &str, space: Space, asks: &mut Asks) -> bool {
        let sees = |n: &Name| all.sees(home, n.seen) && all.sees(star, n.seen);
        asks.steps += 1;
        if asks.busy.iter().any(|b| b.0 == m && *b.1 == *name) { return false }
        let is = all.named(m, name, space);
        if let Some(n) = is && !n.star { return sees(n) }
        if self.waits(all, home, m, name, space, asks) { return true }
        if let Some(n) = is { return sees(n) }
        asks.busy.push((m, name.into()));
        let comes = self.stars.get(&m).into_iter().flatten().any(|&k| all.sees(home, self.imports[k].seen) && (!self.there[k] || match all.find(m, &self.imports[k].is.path, Space::Type) {
            Ok(Is::Module(of)) if self.imports[k].is.name.is_empty() => self.comes_to(all, (home, m), of, name, space, asks),
            Ok(_) => false,
            Err(_) => true,
        }));
        asks.busy.pop();
        comes
    }
    fn hides(&self, all: &Modules, k: usize, space: Space) -> bool { self.open[k][space as usize] && all.named(self.imports[k].home, &self.imports[k].is.name, space).is_some_and(|n| n.star) }
    /// Is there something that a `*` brings of which it is not known whether anything hides it?
    fn is_stuck(&self, all: &Modules) -> bool { self.named.values().flatten().any(|&k| SPACES.into_iter().any(|s| self.hides(all, k, s))) }
    /// Where nothing else comes to light, all that find nothing now never do. They hide nothing, which may be what others
    /// wait for. Gives those that then hide nothing any more.
    fn close(&mut self, all: &Modules) -> Vec<(usize, Space)> {
        if !self.is_stuck(all) { return vec![] }
        let done: Vec<(usize, Space)> = (0..self.open.len()).flat_map(|k| SPACES.map(|s| (k, s))).filter(|&(k, s)| self.open[k][s as usize] && !self.comes(all, k, s, &mut Asks::new(k))).collect();
        let hid = done.iter().filter(|d| self.hides(all, d.0, d.1)).copied().collect();
        for (k, s) in done { self.open[k][s as usize] = false }
        hid
    }
}
/// Is it a path in the library? `std` and `core` always are, which in Rust a `use` can give to something else.
use crate::names::in_library as is_library;
impl Draft {
    /// The table of all names. `items`: what was found, to look up variants, and how much further on in `src` it stands.
    pub fn build<'i>(mut self, items: &mut dyn Iterator<Item = (&'i Item, u32)>, src: &str, diags: &mut Vec<Diag>) -> Modules {
        let mut all = Modules { blocks: self.modules.len() as u16, crates: std::mem::take(&mut self.crates), ..Modules::default() };
        let blocks = all.blocks;
        let number = |m: &mut u16| if (BLOCKS..NOWHERE).contains(m) { *m = *m - BLOCKS + blocks };
        for i in &mut self.items { number(&mut i.home); i.seen.iter_mut().flatten().for_each(number) }
        for i in &mut self.imports { number(&mut i.home); if all.is_block(i.home) { i.seen = i.home } }
        self.blocks.iter_mut().chain(self.modules.iter_mut().map(|m| &mut m.1)).for_each(number);
        let module = |path: &str, up: u16| Module { path: path.into(), up, at: 0, names: vec![] };
        all.list = self.modules.iter().map(|m| module(&m.0, m.1)).chain(self.blocks.iter().map(|&up| module("", up))).collect();
        all.sort();
        let mut put = |m: u16, name: &Arc<str>, space: Space, is: Is, seen: u16| all.list[m as usize].names.push(Name { name: name.clone(), space, is, seen, star: false, vague: false, late: false, by: NOBODY });
        for (i, (_, up, seen, name)) in self.modules.iter().enumerate().filter(|(i, m)| m.1 != *i as u16) { put(*up, &(&**name).into(), Space::Type, Is::Module(i as u16), *seen) }
        for i in &self.items { for (space, seen) in SPACES.into_iter().zip(i.seen) { if let Some(seen) = seen { put(i.home, &i.name, space, Is::Item(i.whole.clone()), seen) } } }
        for m in &mut all.list { m.names.sort_by(|a, b| a.name.cmp(&b.name)) }
        // `everywhere` needs it when the file is read again, after which `scan` knows more of them.
        all.inside = self.items.iter().filter(|i| i.home >= all.blocks).map(|i| ((*i.whole).into(), i.home)).collect();
        all.inside.sort_unstable();
        all.inside.dedup_by(|a, b| a.0 == b.0);
        // The first of each name.
        let mut by_name: Map<&str, (&Item, u32)> = Map::with_capacity_and_hasher(self.items.len(), Default::default());
        for i in items { by_name.entry(&i.0.name).or_insert(i); }
        // An item with `#[derive(..)]` comes out of a macro for rustc. So do the variants in it.
        let has_derive = |is: &Is| matches!(is, Is::Item(is) if by_name.get(&**is).is_some_and(|i| matches!(&i.0.sig, Sig::Struct(s) if s.derives != 0)));
        let late = |is: &Is| has_derive(is) || matches!(is, Is::Item(i) if i.split_once("::").is_some_and(|(of, _)| has_derive(&Is::Item(of.into()))));
        if self.imports.iter().any(|i| i.is.name.is_empty()) { for n in all.list.iter_mut().flat_map(|m| &mut m.names) { n.late = has_derive(&n.is) } }
        let variants = |of: &str| match by_name.get(of).map(|i| &i.0.sig) { Some(Sig::Struct(s)) => s.variants.as_deref(), _ => None };
        // Is it something of this space, if it is a variant or in the library? One that is not there at all counts as a type.
        let is_in = |is: &Is, space: Space| match is {
            Is::Item(is) if is_library(is) => names::is_in(is, space),
            Is::Item(is) if let Some((of, name)) = is.split_once("::") => space == Space::Type || variants(of).into_iter().flatten().any(|v| *v.name == *name && v.form != crate::Form::Named),
            _ => true,
        };
        // From where a variant is seen, which is as public as its enum, whoever brought that.
        let own: Map<&str, u16> = if self.imports.is_empty() { Map::default() } else { self.items.iter().filter_map(|i| Some((&*i.whole, i.seen[0]?))).collect() };
        // Can it be written as `{self}`?
        let holds = |is: &Is| match is {
            Is::Module(_) => true,
            Is::Item(is) if is_library(is) => names::holds(is),
            Is::Item(is) => by_name.get(&**is).is_some_and(|i| i.0.sig.holds()),
        };
        // What an import finds. It is not looked up in what it brings itself.
        let look = |all: &Modules, home: u16, i: &Import, space: Space, waits: Waits| {
            // `{self}` never means a value, not even one that is unclear.
            if i.itself && space == Space::Value { return Err(Wrong::Unknown) }
            let itself = all.is_block(home) && names::cut(&i.path).is_some_and(|p| *p.0 == *i.name);
            // But what another one there brings with this name counts.
            if itself && waits.is_some_and(|w| w(home, &i.name, Space::Type)) { return Err(Wrong::Later) }
            let (is, seen) = all.found(home, if itself { all.list[home as usize].up } else { home }, &i.path, space, waits).or_else(|e| {
                // What is known without any `use`.
                let first = i.path.split("::").next().unwrap_or("");
                match names::everywhere(first) { Some(whole) if matches!(e, Wrong::Unknown) && all.known(home, first, Space::Type).is_none() => Ok((Is::Item(format!("{whole}{}", &i.path[first.len()..]).into()), Some(PUBLIC))), _ => Err(e) }
            })?;
            if !is_in(&is, space) || i.itself && !holds(&is) { return Err(Wrong::Unknown) }
            let seen = seen.or_else(|| match &is { Is::Item(is) => own.get(is.split_once("::")?.0).copied(), _ => None }).unwrap_or(PUBLIC);
            Ok((is, seen))
        };
        let starred = |i: &Import| src.as_bytes()[i.at.0 as usize] == b'*';
        // What a `*` in `home` would bring with this name, if nothing hid it, and whether that is itself not clear.
        // Only what is seen from `to`.
        let brought_to = |all: &Modules, to: u16, home: u16, name: &str, space: Space| self.imports.iter().filter(|b| b.home == home && starred(&b.is) && all.sees(to, b.seen)).filter_map(|b| {
            let is = if b.is.name.is_empty() { match all.find(home, &b.is.path, Space::Type).ok()? {
                Is::Module(m) => return all.all(home, m).find(|n| *n.name == *name && n.space == space).map(|n| (n.is.clone(), n.vague)),
                Is::Item(of) if is_library(&of) => names::inside(&of).contains(&name),
                Is::Item(of) => variants(&of).into_iter().flatten().any(|v| *v.name == *name),
            }.then(|| names::join(match &all.find(home, &b.is.path, Space::Type) { Ok(Is::Item(of)) => of, _ => "" }, name)) } else { (*b.is.name == *name).then(|| b.is.path.to_string()) };
            is.map(|is| Is::Item(is.into())).filter(|is| is_in(is, space)).map(|is| (is, false))
        }).collect::<Vec<(Is, bool)>>();
        let all_brought = |all: &Modules, home: u16, name: &str, space: Space| brought_to(all, home, home, name, space);
        let brought = |all: &Modules, home: u16, name: &str, space: Space| all_brought(all, home, name, space).into_iter().next().map(|b| b.0);
        let several = |all: &Modules, home: u16, name: &str, space: Space| { let list = all_brought(all, home, name, space); list.iter().any(|is| is.1 || is.0 != list[0].0) };
        // Is it something else than what stands there, or can it be?
        let others = |all: &Modules, to: u16, home: u16, own: &Name| brought_to(all, to, home, &own.name, own.space).iter().any(|b| b.1 || b.0 != own.is);
        // What one brings may be what another begins with. What is written out comes first, for it hides what a `*` brings.
        // `changed`: the step in which each module got its last name. `copied`: what a `*` brought, and in which step.
        let (mut step, mut changed, mut copied) = (1u32, vec![0u32; all.list.len()], vec![(0u16, 0u32); self.imports.len()]);
        let mut open = Open::new(&self.imports, starred, |m| all.is_block(m), &is_in);
        // `first`: from where that is seen which a `use` finds first.
        let mut first = vec![[None::<(Is, u16)>, None]; self.imports.len()];
        // What was private when a `use` first came to it, as a type and as a value. rustc does not look again for that one, even if
        // another `*` lets more see it then, but goes on with the other.
        let mut early: Vec<[Option<String>; 2]> = vec![[None, None]; self.imports.len()];
        // What each found, and in which step. That stays so until a module gets a name (`moved`: the last step in which one
        // did), or a block around it: paths do not lead into blocks.
        let mut told: Vec<(u32, [Result<(Is, u16), Wrong>; 2])> = self.imports.iter().map(|_| (0, [Err(Wrong::Unknown), Err(Wrong::Unknown)])).collect();
        let mut moved = 1;
        let begins: Vec<&str> = self.imports.iter().map(|i| names::cut(&i.is.path).map_or(&*i.is.path, |p| p.0)).collect();
        // Is that nothing of a block around the `use`? Then the path means there what it means in the module.
        let outside = |all: &Modules, k: usize| { let home = self.imports[k].home; all.is_block(home) && all.around(home).filter(|&m| all.is_block(m)).all(|m| all.list[m as usize].names.iter().all(|n| *n.name != *begins[k])) };
        // Many functions have the same `use`. `u32`: the step again.
        let mut shared: Map<(u16, &str, bool), (u32, [Result<(Is, u16), Wrong>; 2])> = Map::default();
        let mut both = |all: &Modules, k: usize, step: u32, moved: u32, open: Option<&Open>| {
            let Brought { home, is: i, .. } = &self.imports[k];
            let ask = |m: u16, name: &str, space: Space| open.is_some_and(|o| o.waits(all, *home, m, name, space, &mut Asks::new(k)));
            let waits: Waits = if open.is_some_and(|o| o.rounds) { Some(&ask) } else { None };
            let module = all.module(*home);
            let may_be_inside = |o: &Open| o.stars.contains_key(&module) || all.around(*home).any(|m| all.is_block(m) && o.named.contains_key(&(m, begins[k])));
            if !outside(all, k) || open.is_some_and(may_be_inside) { return SPACES.map(|space| look(all, *home, i, space, waits)) }
            let it = shared.entry((module, &*i.path, i.itself)).or_insert((0, [Err(Wrong::Unknown), Err(Wrong::Unknown)]));
            if it.0 < moved { *it = (step, SPACES.map(|space| look(all, module, i, space, waits))) }
            it.1.clone()
        };
        let old = |all: &Modules, home: u16, told: u32, moved: u32, changed: &[u32]| told < moved || all.around(home).any(|m| changed[m as usize] > told);
        // As in rustc, all look first in each round, and then all is put in its place that was found: `use self::N; pub use self::N as J;`
        // both find the `N` of a `*`. What a `*` brings is passed on at once to others. Where that makes no difference,
        // each sees at once what those before it found.
        let rounds = open.rounds;
        let all_imports: Vec<usize> = (0..self.imports.len()).collect();
        for _ in 0..4 * self.imports.len() + 8 {
            let mut more = false;
            let mut stars: Vec<(usize, Is)> = vec![];
            for group in all_imports.chunks(if rounds { all_imports.len() } else { 1 }) {
                step += 1;
                let mut news = vec![];
                for &k in group {
                    let Brought { home, is: i, .. } = &self.imports[k];
                    if i.name.is_empty() {
                        let waits = |m: u16, name: &str, space: Space| open.waits(&all, *home, m, name, space, &mut Asks::new(usize::MAX));
                        match all.found(*home, *home, &i.path, Space::Type, if rounds { Some(&waits) } else { None }) {
                            Ok((is, _)) => stars.push((k, is)),
                            Err(Wrong::Private(n)) if rounds => { early[k][0].get_or_insert(n); }
                            _ => {}
                        }
                    } else if old(&all, *home, told[k].0, moved, &changed) {
                        told[k] = (step, both(&all, k, step, moved, Some(&open)));
                        if rounds { for (e, t) in early[k].iter_mut().zip(&told[k].1) { if let Err(Wrong::Private(n)) = t { e.get_or_insert_with(|| n.clone()); } } }
                        news.push(k);
                    }
                }
                // What finds nothing now, and never will, hides nothing.
                let never: Vec<(usize, Space)> = if !rounds { vec![] } else {
                    news.iter().flat_map(|&k| SPACES.map(|s| (k, s))).filter(|&(k, s)| open.open[k][s as usize] && told[k].1[s as usize].as_ref().is_err_and(|e| !matches!(e, Wrong::Later)) && !open.comes(&all, k, s, &mut Asks::new(k))).collect()
                };
                for k in news {
                    let Brought { home, is: i, seen, .. } = &self.imports[k];
                    // What it brings itself may be what it finds the next time; in a block only if its path begins with that.
                    let alone = !rounds && all.is_block(*home) && *begins[k] != *i.name;
                    let mut brings = false;
                    for space in SPACES { if let Ok((is, at)) = told[k].1[space as usize].clone() {
                        // Later it may find itself, or something that only others hide from it.
                        let found = &mut first[k][space as usize];
                        if found.is_none() && !starred(i) && open.open.get(k).is_some_and(|o| !o[space as usize]) { continue }
                        if found.get_or_insert_with(|| (is.clone(), at)).0 != is { continue }
                        let seen = if &*i.name == names::NOTHING { home } else { seen };
                        // Any number of traits can be brought in without a name, and each more than once: it is known wherever one of them is.
                        let name: Cow<str> = if matches!(&*i.name, "_" | names::NOTHING) {
                            let of = match &is { Is::Item(is) => &**is, _ => &*i.path };
                            let mut name = names::nameless(of);
                            if *seen != PUBLIC {
                                name += " only";
                                let mut m = *home;
                                while m != *seen && m != all.list[m as usize].up { (m, name) = (all.list[m as usize].up, name + " up") }
                            }
                            name.into()
                        } else { (&*i.name).into() };
                        let come = (starred(i), late(&is));
                        brings |= all.bring(*home, &name, space, is, all.narrow(at, *seen), come, step + 1);
                        if rounds { (open.open[k][space as usize], open.found[k], open.there[k]) = (false, true, true) }
                    } }
                    if !brings { continue }
                    more = true;
                    // It looks again if others find something more in this module.
                    if !alone { step += 1 } // `bring` was told so.
                    changed[*home as usize] = step;
                    if !all.is_block(*home) { moved = step }
                }
                for (k, space) in never {
                    let m = self.imports[k].home;
                    if open.hides(&all, k, space) { (more, step) = (true, step + 1); all.touch(m, &self.imports[k].is.name, space, step); changed[m as usize] = step; if !all.is_block(m) { moved = step } }
                    open.open[k][space as usize] = false;
                }
            }
            let mut from: Map<u16, Vec<usize>> = Map::default();
            for (n, (_, is)) in stars.iter().enumerate() { if let Is::Module(m) = is { from.entry(*m).or_default().push(n) } }
            let (mut next, mut turns, begun) = (vec![], 0, step);
            for n in 0..stars.len() {
                next.push((n, 0));
                while let Some((n, news)) = next.pop() {
                    let (k, is) = &stars[n];
                    let (k, Brought { home, seen, .. }) = (*k, &self.imports[*k]);
                    let brings = match is {
                        Is::Module(m) => {
                            if copied[k].1 != 0 && copied[k].0 == *m && changed[*m as usize] <= copied[k].1 { continue }
                            // Too often around: this cannot be, and nothing would be lost but time.
                            turns += 1;
                            if turns > 100 * stars.len() + 10_000 { continue }
                            let is_old = copied[k].1 != 0 && copied[k].0 == *m;
                            // One whose turn has not come yet passes on only what is new there, as in rustc: something else may bring the rest first.
                            // At its turn it brings what was there before this round. All that came since it has passed on.
                            let since = if is_old { (copied[k].1, u32::MAX) } else if news > 0 { (news, u32::MAX) } else { (0, begun) };
                            if is_old || news == 0 { copied[k] = (*m, step) }
                            all.copy(*home, *m, *seen, (k as u32, since, step + 1), |n| open.is_open(*m, &n.name, n.space))
                        }
                        Is::Item(_) if open.there[k] => false,
                        Is::Item(of) => {
                            let names = if is_library(of) { names::inside(of) } else { variants(of).into_iter().flatten().map(|v| &*v.name).collect() };
                            let seen = own.get(&**of).map_or(*seen, |at| all.narrow(*at, *seen));
                            let mut brings = false;
                            for n in names {
                                let is = Is::Item(names::join(of, n).into());
                                for space in SPACES { if is_in(&is, space) { brings |= all.bring(*home, n, space, is.clone(), seen, (true, late(&is)), step + 1) } }
                            }
                            brings
                        }
                    };
                    // Even if it brings nothing, others may have waited for it.
                    if news == 0 { more |= !std::mem::replace(&mut open.there[k], true) }
                    more |= brings;
                    if !brings { continue }
                    // What just came has the next step.
                    let news = step;
                    step += 1;
                    changed[*home as usize] = step;
                    if !all.is_block(*home) { moved = step }
                    next.extend(from.get(home).into_iter().flatten().rev().map(|&n| (n, news)));
                }
            }
            if more { continue }
            step += 1;
            let closed = open.close(&all);
            if closed.is_empty() { break }
            for (k, space) in closed { let m = self.imports[k].home; all.touch(m, &self.imports[k].is.name, space, step); changed[m as usize] = step; if !all.is_block(m) { moved = step } }
        }
        let stuck = open.is_stuck(&all);
        let mut stars = vec![];
        for (Brought { home, is: i, seen, .. }, told) in self.imports.iter().zip(&mut told).filter(|(b, _)| b.is.name.is_empty()) {
            told.1[0] = look(&all, *home, i, Space::Type, None);
            if let Ok((Is::Module(m), _)) = told.1[0] && m != *home { stars.push((*home, m, *seen)) }
        }
        for (k, (Brought { home, is: i, .. }, told)) in self.imports.iter().zip(&mut told).enumerate() {
            if i.name.is_empty() {} else if rounds || old(&all, *home, told.0, moved, &changed) { told.1 = both(&all, k, step + 1, step + 1, None) }
        }
        // What stands behind the names that are not clear. One of them may be brought on by another `*`.
        while all.list.iter().any(|m| m.names.iter().any(|n| n.vague && n.space == Space::Type)) {
            let mut more = vec![];
            for Brought { home, is: i, .. } in &self.imports {
                let vague = |name: &str| all.named(*home, name, Space::Type).is_some_and(|n| n.vague);
                let mut put = |name: &str, is: &Is| if let Is::Item(is) = is && vague(name) { more.push((*home, name.into(), is.clone())) };
                match all.find(*home, &i.path, Space::Type) {
                    Ok(Is::Module(m)) if i.name.is_empty() && m != *home => for n in all.all(*home, m).filter(|n| n.space == Space::Type) {
                        if n.vague { for u in all.unclear.iter().filter(|u| u.0 == m && u.1 == n.name) { put(&n.name, &Is::Item(u.2.clone())) } } else { put(&n.name, &n.is) }
                    },
                    Ok(Is::Item(of)) if i.name.is_empty() && is_library(&of) => for n in names::inside(&of) { put(n, &Is::Item(names::join(&of, n).into())) },
                    Ok(is @ Is::Item(_)) if starred(i) => put(&i.name, &is),
                    _ => {}
                }
            }
            more.sort_unstable();
            more.dedup();
            if more == all.unclear { break }
            all.unclear = more;
        }
        // An item with `#[derive(..)]` hides no more than what a `*` brings.
        let derived = |all: &Modules, m: u16, is: &Is| has_derive(is) && matches!(is, Is::Item(is) if
            if all.is_block(m) { all.inside.binary_search_by(|i| (*i.0).cmp(is)).is_ok_and(|i| all.inside[i].1 == m) } else { is.strip_suffix(short(is)).is_some_and(|of| of.strip_suffix(SEP).unwrap_or(of) == &*all.list[m as usize].path) });
        // Does a `*` bring to `m` such an item, and does another one bring something else to where that stands? That one is known
        // first, if it has no `#[derive(..)]`, and rustc takes it.
        fn shaky(all: &Modules, m: u16, name: &str, space: Space, been: &mut Vec<u16>, from: &dyn Fn(&Modules, u16) -> Vec<u16>, is: &dyn Fn(&Modules, u16, u16, &Name) -> bool) -> bool {
            if been.contains(&m) { return false }
            been.push(m);
            from(all, m).into_iter().any(|of| all.named(of, name, space).is_some_and(|n| all.sees(m, n.seen) && if n.star { shaky(all, of, name, space, been, from, is) } else { is(all, m, of, n) }))
        }
        let from = |all: &Modules, m: u16| self.imports.iter().filter(|b| b.home == m && b.is.name.is_empty()).filter_map(|b| match all.find(m, &b.is.path, Space::Type) { Ok(Is::Module(of)) if of != m => Some(of), _ => None }).collect();
        let is_shaky = |all: &Modules, m: u16, name: &str, space: Space| shaky(all, m, name, space, &mut vec![], &from, &|all, to, m, n| derived(all, m, &n.is) && brought_to(all, to, m, name, space).iter().any(|b| b.1 || b.0 != n.is && !has_derive(&b.0)));
        // One with a `#[derive(..)]` comes when all `*` are known already, and they pass it on at once. What a `use` with a name passes on
        // comes later, and lets nobody see more for whom rustc asked before. From where is it seen in `m` until then?
        let seen_first = |m: u16, n: &Name| -> Option<u16> {
            let Is::Item(is) = &n.is else { return None };
            let of = if let Ok(i) = all.inside.binary_search_by(|i| (*i.0).cmp(is)) { all.inside[i].1 } else { all.numbered(is.strip_suffix(short(is))?.trim_end_matches(SEP))? };
            let mut at: Map<u16, u16> = [(of, all.named(of, &n.name, n.space).filter(|o| !o.star && o.is == n.is)?.seen)].into_iter().collect();
            loop {
                let mut more = false;
                for &(home, from, seen) in &stars {
                    let Some(&low) = at.get(&from).filter(|&&low| all.sees(home, low) && all.named(home, &n.name, n.space).is_some_and(|o| o.star && o.is == n.is)) else { continue };
                    let now = all.narrow(low, seen);
                    if at.get(&home).is_none_or(|&old| !all.covers(old, now)) { at.insert(home, now); more = true }
                }
                if !more { return at.get(&m).copied() }
            }
        };
        let too_soon = |home: u16, i: &Import, seen: u16| -> Option<String> {
            let mut path = &*i.path;
            let (m, name) = loop {
                let Some((before, name)) = path.rsplit_once("::") else { break (home, path) };
                if let Ok(Is::Module(m)) = all.find(home, before, Space::Type) { break (m, name) }
                path = before;
            };
            let passes = path.len() == i.path.len() && !matches!(&*i.name, "" | names::NOTHING);
            let mut is = None;
            for n in SPACES.iter().filter_map(|&s| all.named(m, name, s)) {
                if !n.star || n.vague || !has_derive(&n.is) { return None }
                if seen_first(m, n).is_none_or(|at| all.sees(home, at) && (!passes || all.covers(at, seen))) { return None }
                is = Some(name.to_string());
            }
            is
        };
        let mut hides: Map<(u16, &str, usize), bool> = Map::default();
        for (k, Brought { home, is: i, seen, testing }) in self.imports.iter().enumerate() {
            let mut bad = |code, m: String| diags.push(diag(code, i.at.0, i.at.1, m));
            let name = crate::written::last(&i.path);
            // Something that a `*` brings may not hide, for what a `use` begins with, another thing of this name further out,
            // even if the whole `use` is just that name.
            let begins = begins[k];
            let spaces = if i.itself || begins.len() < i.path.len() { &SPACES[..1] } else { &SPACES[..] };
            let unclear = || spaces.iter().any(|&space| {
                for m in all.around(*home) {
                    let named = all.named(m, begins, space);
                    let is = match named {
                        Some(n) if n.star => { if n.vague || is_shaky(&all, m, begins, space) { return true } Some(n.is.clone()) }
                        // It is only this `use` itself, which hides what a `*` brings here.
                        Some(_) if m == *home && *begins == *i.name => if several(&all, m, begins, space) || is_shaky(&all, m, begins, space) { return true } else { brought(&all, m, begins, space) },
                        Some(n) if derived(&all, m, &n.is) => { if others(&all, m, m, n) { return true } Some(n.is.clone()) }
                        Some(_) => return false,
                        None => None,
                    };
                    let Some(is) = is else { continue };
                    let outer = if all.is_block(m) { all.known(all.list[m as usize].up, begins, space).map(|o| o.is.clone()) } else { None };
                    let outer = outer.or_else(|| all.crate_of(*home, begins).filter(|_| space == Space::Type).map(Is::Module)).or_else(|| names::everywhere(begins).map(|n| Is::Item(n.into())).filter(|is| matches!(begins, "Some" | "None" | "Ok" | "Err") || is_in(is, space)));
                    return outer.is_some_and(|o| o != is);
                }
                false
            });
            let unclear = !matches!(begins, "crate" | "self" | "super") && if outside(&all, k) { *hides.entry((all.module(*home), begins, spaces.len())).or_insert_with(unclear) } else { unclear() };
            if unclear {
                bad("ambiguous", format!("there is another `{begins}` further out or behind a `*`, and rustc does not decide between them here; begin this path with `crate`, `self`, `super` or `std`"));
                continue;
            }
            let mut found = vec![];
            let mut wrong = None;
            for space in SPACES.into_iter().take(if i.name.is_empty() { 1 } else { 2 }) {
                match told[k].1[space as usize].clone() {
                    Ok((is, at)) => found.push((is, first[k][space as usize].as_ref().map_or(at, |f| f.1))),
                    // The other space says nothing better than that there is no such name.
                    Err(e) => if !matches!((&wrong, &e), (Some(Wrong::Vague(_)), _) | (Some(_), Wrong::Unknown)) { wrong = Some(e) },
                }
            }
            match wrong {
                Some(Wrong::Vague(n)) => { bad("ambiguous", format!("`{n}` is brought in by more than one `*`; write out which one is meant")); continue }
                Some(Wrong::Private(n)) if found.is_empty() => { bad("private", format!("`{n}` is private: only the module that it stands in, and those in that, can use it; write `pub` before it")); continue }
                _ if found.is_empty() && i.itself && all.find(*home, &i.path, Space::Type).or_else(|_| all.find(*home, &i.path, Space::Value)).is_ok() => { bad("unknown-path", names::not_itself(&i.path)); continue }
                _ if found.is_empty() => { bad("unknown-path", format!("there is no `{}` here", i.path)); continue }
                _ => {}
            }
            if let Some(n) = early[k].iter().zip(&told[k].1).find_map(|(e, t)| e.as_ref().filter(|_| t.is_ok())) {
                bad("ambiguous", format!("only a `*` that comes later lets `{n}` be seen here, and rustc does not wait for that; write the path of the module that it is defined in"));
                continue;
            }
            if let Some(n) = if stars.is_empty() { None } else { too_soon(*home, i, *seen) } {
                bad("ambiguous", format!("`{n}` has a `#[derive(..)]`, and rustc may know it first from a `*` that lets fewer see it; write the path of the module that it is defined in"));
                continue;
            }
            let undecided = stuck && open.open[k] != [false; 2] && i.path.contains("::");
            if undecided || !starred(i) && SPACES.iter().any(|&s| told[k].1[s as usize].as_ref().is_ok_and(|f| first[k][s as usize].as_ref().is_none_or(|b| b.0 != f.0))) {
                bad("ambiguous", format!("what `{}` is hangs on what this `use` itself hides or passes on to a `*`, and rustc does not decide that; write the path of the module that `{name}` is defined in", i.path));
                continue;
            }
            // rustc lets others see what a `*` brings there, behind an item with `#[derive(..)]` that they do not see.
            if i.name.is_empty() && let Is::Module(m) = found[0].0 && m != *home && self.imports.iter().any(|b| b.home == m && starred(&b.is))
                && let Some(n) = all.list[m as usize].names.iter().find(|n| !n.star && !all.sees(*home, n.seen) && derived(&all, m, &n.is) && others(&all, *home, m, n)) {
                bad("unsupported", format!("this `*` also stands for a `*` in there, which brings a `{0}` other than the private `{0}` there; write out in a `use` which names are wanted", n.name));
                continue;
            }
            if i.name.is_empty() && found[0].0 == Is::Module(*home) { bad("unknown-path", "a module cannot bring in itself".into()); continue }
            // `use self::name;` writes out what a `*` brings there, but does not say which of several.
            if !all.is_block(*home) && !starred(i) && *name == *i.name && let Some(of) = i.path.strip_suffix(name).and_then(|p| p.strip_suffix("::"))
                && all.find(*home, of, Space::Type).is_ok_and(|m| m == Is::Module(*home))
                && SPACES.iter().any(|&space| several(&all, *home, name, space)) {
                bad("ambiguous", format!("`{name}` is brought in by more than one `*`; write out which one is meant"));
                continue;
            }
            // What a `use` brought is passed on no further than that says. In one of the spaces is enough.
            if !matches!(&*i.name, "" | names::NOTHING) && !starred(i) && found.iter().all(|(is, at)| *is != Is::Module(0) && !all.covers(*at, *seen)) {
                bad("private", format!("`{name}` is private, so it cannot be brought in with more `pub` than that"));
                continue;
            }
            for (is, _) in &found {
                let Is::Item(is) = is else { continue };
                if is_library(is) {
                    if names::exists(is) && !(i.name.is_empty() && names::inside(is).is_empty()) { continue }
                    match crate::rust_names::lacking(is) { Some(m) => bad("unsupported", m.into()), None => bad("unknown-path", format!("there is no `{is}` in the library of Rust")) }
                    break;
                }
                let (of, rest) = is.split_once("::").map_or((&**is, ""), |(a, b)| (a, b));
                if !testing && let Some(it) = by_name.get(of).filter(|i| i.0.testing) { diags.push(only_for_tests(it.0, i.at)); break }
                let variants = variants(of);
                if i.name.is_empty() && rest.is_empty() && let Some(v) = variants.into_iter().flatten().find(|v| names::is_library(&v.name)) { diags.push(names::only_the_library(&v.name, i.at)); break }
                if i.name.is_empty() && !rest.is_empty() || i.name.is_empty() && variants.is_none() || !rest.is_empty() && !variants.is_some_and(|v| v.iter().any(|v| *v.name == *rest)) {
                    bad("unknown-path", format!("there is no `{}` here that `use` can bring in", i.path));
                    break;
                }
            }
        }
        // Two things of one name.
        let inside: Set<(u16, &str)> = self.modules.iter().filter(|m| !m.3.is_empty()).map(|m| (m.1, &*m.3)).collect();
        let twice = |name: &str, at: (u32, u32)| diag("duplicate-name", at.0, at.1, format!("`{name}` is defined more than once"));
        if !self.imports.is_empty() {
            let mut own: Set<(u16, &str, Space)> = inside.iter().map(|m| (m.0, m.1, Space::Type)).collect();
            for i in &self.items { own.extend(SPACES.into_iter().filter(|s| i.seen[*s as usize].is_some()).map(|s| (i.home, &*i.name, s))) }
            for (Brought { home, is: i, .. }, told) in self.imports.iter().zip(&told).filter(|(i, _)| !starred(&i.is) && !matches!(&*i.is.name, "_" | names::NOTHING)) {
                let news = SPACES.map(|space| told.1[space as usize].is_err() || own.insert((*home, &i.name, space)));
                if news != [true; 2] { diags.push(twice(&i.name, i.at)) }
            }
        }
        for i in self.items.iter().filter(|i| i.seen[0].is_some() && inside.contains(&(i.home, &*i.name))) {
            let at = by_name.get(&*i.whole).map_or(0, |i| i.0.start + i.1);
            diags.push(twice(&i.name, (at, at + 1)));
        }
        for m in &mut all.list {
            m.names.iter_mut().for_each(|n| { n.late = false; if rounds { n.by = NOBODY } });
            m.names.sort_by(|a, b| (&a.name, a.space).cmp(&(&b.name, b.space)))
        }
        all.index = Index::new(&all.list);
        all
    }
}
impl Modules {
    /// Find the order of the paths.
    pub fn sort(&mut self) {
        self.order = (0..self.list.len() as u16).collect();
        self.order.sort_by(|&a, &b| self.list[a as usize].path.cmp(&self.list[b as usize].path));
    }
    /// Is everything that can see `b` able to see `a` too?
    fn covers(&self, a: u16, b: u16) -> bool { a == PUBLIC || b != PUBLIC && self.sees(b, a) }
    fn narrow(&self, a: u16, b: u16) -> u16 { if self.covers(a, b) { b } else { a } }
    /// Several things have the name `n`, and one more, seen from `at`. rustc says that to those that see what came first. If
    /// something in it comes late, that may be any of them. True if more see it now.
    fn widen(&self, n: &mut Name, at: u16) -> bool {
        if !n.late || self.covers(n.seen, at) { return false }
        n.seen = if self.covers(at, n.seen) { at } else { PUBLIC };
        true
    }
    /// Add all that a `*` after the module `from` brings to `home`, without what `waits` there. False if it is there.
    /// `by`: this `*`, `since`: when it last did so (0: never), `until`: only what was there then already, `step`: now.
    fn copy(&mut self, home: u16, from: u16, seen: u16, (by, (since, until), step): (u32, (u32, u32), u32), waits: impl Fn(&Name) -> bool) -> bool {
        if home == from { return false }
        let mut list = std::mem::take(&mut self.list[home as usize].names);
        let (mut at, mut added, mut more) = (0, Vec::<Name>::new(), false);
        for n in self.all(home, from).filter(|n| (since == 0 || n.by.1 > since) && n.by.2 <= until && &*n.name != "_" && !(n.star && waits(n))) {
            let is_it = |o: &Name| o.name == n.name && o.space == n.space;
            at += list[at..].partition_point(|o| o.name < n.name);
            let end = at + list[at..].iter().take_while(|o| o.name == n.name).count();
            let old = list[at..end].iter_mut().find(|o| is_it(o)).or_else(|| added.last_mut().filter(|o| is_it(o)));
            match old {
                None => { let at = self.narrow(n.seen, seen); added.push(Name { seen: at, star: true, by: (by, step, step), ..n.clone() }) }
                // The same twice is seen wherever one of them is. But if the one that brought it first says something new, that
                // counts alone, as in rustc.
                Some(old) => if old.star {
                    let at = self.narrow(n.seen, seen);
                    let new = if old.vague || n.vague || old.is != n.is {
                        let first = !std::mem::replace(&mut old.vague, true);
                        old.late |= n.late;
                        self.widen(old, at) || first
                    } else { let new = old.by.0 == by || !self.covers(old.seen, at); if new { old.seen = at } new };
                    if new { (old.by.1, more) = (step, true) }
                },
            }
        }
        more |= !added.is_empty();
        if !added.is_empty() { list.append(&mut added); list.sort_by(|a, b| a.name.cmp(&b.name)) }
        self.list[home as usize].names = list;
        more
    }
    /// What a `*` brought here counts from now on.
    fn touch(&mut self, home: u16, name: &str, space: Space, step: u32) { for n in self.list[home as usize].names.iter_mut().filter(|n| *n.name == *name && n.space == space) { n.by.1 = step } }
    /// Add what a `use` brings. False if it is there.
    fn bring(&mut self, home: u16, name: &str, space: Space, is: Is, seen: u16, (star, late): (bool, bool), step: u32) -> bool {
        let list = &mut self.list[home as usize].names;
        let from = list.partition_point(|n| *n.name < *name);
        let same = list[from..].iter().take_while(|n| *n.name == *name).position(|n| n.space == space).map(|i| from + i);
        let new = Name { name: name.into(), space, is, seen, star, vague: false, late, by: (u32::MAX, step, step) };
        let Some(old) = same.map(|i| list[i].clone()) else { list.insert(from, new); return true };
        if old.star && !star { list[same.unwrap()] = new; return true }
        if star {
            if !old.star { return false }
            let mut n = Name { late: old.late || late, ..old };
            // The same twice is seen wherever one of them is.
            let more = if n.vague || n.is != new.is { let first = !std::mem::replace(&mut n.vague, true); self.widen(&mut n, seen) || first }
                else { let more = !self.covers(n.seen, seen); if more { n.seen = seen } more };
            if more { n.by.1 = step }
            self.list[home as usize].names[same.unwrap()] = n;
            return more;
        }
        // Two that are written out: the caller reports what is there twice.
        if list[from..].iter().take_while(|n| *n.name == *name).any(|n| n.space == space && n.is == new.is) { return false }
        list.insert(from, new);
        true
    }

    /// Something that more can see than one of the types in it. rustc only warns of that, but says no where
    /// somebody then has a value of such a type.
    /// `of_item`: from where the item of this name can be seen.
    pub fn exposed(&self, items: &[Item], seen: &[u16], of_item: impl Fn(&str) -> u16) -> Vec<Diag> {
        let mut out = vec![];
        for (item, at) in items.iter().zip(seen) {
            // Without modules all can be seen by all.
            if self.list.len() < 2 && !matches!(item.sig, Sig::Impl(_)) { continue }
            // What everybody sees is no more than what the whole file does.
            let mut at = if *at == PUBLIC && (self.crates.is_empty() || !item.name.contains(CRATE)) { 0 } else { *at };
            let owner = crate::owner(&item.name);
            if !owner.is_empty() && !owner.starts_with('<') { at = self.narrow(of_item(owner), at) }
            let mut worst = None;
            let mut look_from = |t: &Type, at: u16| t.walk(&mut |t| {
                if let Some(name) = name_in(t) && !self.covers(of_item(name), at) { worst = Some(short(name).to_string()) }
            });
            let mut look = |t: &Type| look_from(t, at);
            match &item.sig {
                Sig::Fn(_) if owner.starts_with('<') => continue,
                Sig::Fn(f) => {
                    for t in f.params.iter().chain([&f.ret]) { look(t) }
                    for t in f.generics.iter().flat_map(|g| g.opaque.iter().flatten()).flat_map(TraitRef::parts) { look(t) }
                }
                Sig::Struct(s) => {
                    for f in s.variants.iter().flatten().flat_map(|v| &v.fields) { look(&f.ty) }
                    // What only its module sees may be of any type.
                    for f in s.fields.iter().filter(|f| f.open > 0) { look_from(&f.ty, if f.open == crate::OPEN { at } else { self.narrow(self.further_out(self.home_of(&item.name), f.open), at) }) }
                }
                Sig::Const(c) => look(&c.ty),
                Sig::Alias(a) => look(&a.ty),
                // Here rustc says no at once, also in the root of the file.
                Sig::Impl(i) => {
                    let mut at = of_item(&i.of.name);
                    for t in [&i.around.this].into_iter().chain(i.of.parts()) { t.walk(&mut |t| if let Some(n) = name_in(t) { at = self.narrow(of_item(n), at) }) }
                    for a in &i.assoc { a.1.walk(&mut |t| if let Some(n) = name_in(t) && !self.covers(of_item(n), at) { worst = Some(short(n).to_string()) }) }
                }
                _ => {}
            }
            if let Some(name) = worst {
                out.push(diag("unsupported", item.start, item.start + 1, format!("the type `{name}` is private, but more than its module can see it here; write `pub` before that too")));
            }
        }
        out
    }
}
