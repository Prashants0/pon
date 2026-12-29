//! The modules of a file: what a name means in each of them, and from where it can be seen.
//!
//! An item in a module is called by its whole path from the root of the file, joined by a character that
//! no name can contain: the function `area` of `Circle` in `mod shapes` is `shapes›Circle::area`. So for
//! everything that comes after this, a module is only the first part of a name.
//!
//! `scan` reads a file with modules twice: once to learn the names, and once to say with them what the
//! declarations mean. The names in bodies are looked up when those are checked.
use crate::names::{self, Import};
use crate::written::TraitRef;
use crate::{Item, Sig, Type, diag};
use pon_ir::Diag;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

/// What stands between the modules and the name of an item.
pub const SEP: char = '›';
/// Seen from everywhere.
pub const PUBLIC: u16 = u16::MAX;
/// Where a text stands that was read elsewhere, and in which every name begins at the root.
pub const NOWHERE: u16 = u16::MAX - 1;
/// The item of a file that holds this table.
pub const ITEM: &str = "#modules";

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Modules {
    pub list: Vec<Module>,
    /// The items that do not stand in the module that their name begins with.
    pub homes: Vec<(Box<str>, u16)>,
    /// What an `impl` has that is not seen everywhere, and from where it is.
    pub hidden: Vec<(Box<str>, u16)>,
    /// The numbers of the modules, in the order of their paths.
    pub order: Vec<u16>,
    /// Does a `use` outside of functions end in `*`?
    pub stars: bool,
    /// All that a name may mean of which several `*` bring different things: the module, the name, and one of them.
    pub unclear: Vec<(u16, Arc<str>, Arc<str>)>,
}
/// `path`: as in the names of its items. `up`: the module around it. The names are in order.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Module { pub path: Box<str>, pub up: u16, pub names: Vec<Name> }
/// Something that a name means. `seen`: the module in and below which it is known. `star`: a `*` brought
/// it, so that others hide it. `vague`: several did, and it is not the same. `bare`: a struct without its
/// constructor, because the module that brought it in does not see its fields.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Name { pub name: Arc<str>, pub is: Is, pub seen: u16, pub star: bool, pub vague: bool, pub bare: bool }
/// The name of an item or a path in the library, or a module.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Is { Item(Arc<str>), Module(u16) }

/// Why a path leads nowhere.
#[derive(Debug)]
pub enum Wrong { Unknown, Private(String), Vague(String) }

/// The name of an item without the modules around it.
pub fn short(name: &str) -> &str { name.rfind(SEP).map_or(name, |i| &name[i + SEP.len_utf8()..]) }
/// The name of an item as a program writes it, from the root on.
pub fn path(name: &str) -> String { name.replace(SEP, "::") }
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

impl Modules {
    /// Is `home` the module `at`, or below it?
    pub fn sees(&self, mut home: u16, at: u16) -> bool {
        if at == PUBLIC || home == NOWHERE { return true }
        loop {
            if home == at { return true }
            if home == 0 { return false }
            home = self.list[home as usize].up;
        }
    }
    /// The module in which an item stands, or in which its `impl` does.
    pub fn home_of(&self, name: &str) -> u16 {
        let find = |n: &str| self.homes.binary_search_by(|h| (*h.0).cmp(n)).ok().map(|i| self.homes[i].1);
        if let Some(h) = find(name).or_else(|| find(crate::owner(name))) { return h }
        self.numbered(name.rfind(SEP).map_or("", |i| &name[..i])).unwrap_or(0)
    }
    fn numbered(&self, path: &str) -> Option<u16> { self.order.binary_search_by(|&m| (*self.list[m as usize].path).cmp(path)).ok().map(|i| self.order[i]) }
    /// From where a function or constant of an `impl` can be seen.
    pub fn hides(&self, home: u16, name: &str) -> bool {
        self.hidden.binary_search_by(|h| (*h.0).cmp(name)).is_ok_and(|i| !self.sees(home, self.hidden[i].1))
    }
    fn named(&self, m: u16, name: &str, module: bool) -> Option<&Name> {
        let list = &self.list[m as usize].names;
        let from = list.partition_point(|n| *n.name < *name);
        list[from..].iter().take_while(|n| *n.name == *name).find(|n| matches!(n.is, Is::Module(_)) == module)
    }
    /// The module that a path begins with, if it says so, and the rest of it.
    fn begin<'p>(&self, home: u16, path: &'p str) -> Result<(Option<u16>, &'p str), Wrong> {
        let here = if home == NOWHERE { 0 } else { home };
        let (mut at, mut rest) = (None, path);
        loop {
            let (first, more) = rest.split_once("::").unwrap_or((rest, ""));
            at = Some(match (first, at) {
                ("crate", None) => 0,
                ("self", None) => here,
                ("super", _) => match at.unwrap_or(here) { 0 => return Err(Wrong::Unknown), m => self.list[m as usize].up },
                _ => return Ok((at, rest)),
            });
            rest = more;
        }
    }
    /// What a path that is written in `home` leads to: an item, with what comes after it, or a module.
    /// `module`: rather a module, if there are both.
    pub fn find(&self, home: u16, path: &str, module: bool) -> Result<Is, Wrong> { self.found(home, path, module).map(|f| f.0) }
    /// The same, with how the last name of the path is known, or that of the enum in front of it: from where it is seen, and `bare`.
    fn found(&self, home: u16, path: &str, module: bool) -> Result<(Is, u16, bool), Wrong> {
        let (mut at, mut rest) = self.begin(home, path)?;
        if rest.is_empty() { return at.map(|m| (Is::Module(m), PUBLIC, false)).ok_or(Wrong::Unknown) }
        loop {
            let (first, more) = rest.split_once("::").map_or((rest, None), |(a, b)| (a, Some(b)));
            let m = at.unwrap_or(if home == NOWHERE { 0 } else { home });
            let wants = more.is_some() || module;
            let Some(found) = self.named(m, first, wants).or_else(|| self.named(m, first, !wants)) else {
                if at.is_some() || !matches!(first, "std" | "core" | "alloc") { return Err(Wrong::Unknown) }
                return Ok((Is::Item(more.map_or("std".into(), |r| format!("std::{r}")).into()), PUBLIC, false));
            };
            if !self.sees(home, found.seen) { return Err(Wrong::Private(first.into())) }
            if found.vague { return Err(Wrong::Vague(first.into())) }
            match (&found.is, more) {
                (Is::Module(m), Some(more)) => (at, rest) = (Some(*m), more),
                (is, None) => return Ok((is.clone(), found.seen, found.bare)),
                (Is::Item(is), Some(more)) => return Ok((Is::Item(format!("{is}::{more}").into()), found.seen, false)),
            }
        }
    }
    /// The whole name of what a path means that is written in `home`. One that means nothing gets a name that
    /// nothing has, from which `explain` can say why.
    pub fn real<'n>(&self, home: u16, path: &'n str) -> Cow<'n, str> {
        if path.contains(SEP) || path.starts_with(['<', '#', '{']) || path.starts_with("::") || path.starts_with("std::") { return path.into() }
        match self.find(home, path, false) {
            Ok(Is::Item(is)) => { let s = names::plain(&is); s.to_string().into() }
            Ok(Is::Module(_)) => format!("?module{SEP}{path}").into(),
            Err(Wrong::Private(name)) => format!("?private{SEP}{name}").into(),
            Err(Wrong::Vague(name)) => format!("?vague{SEP}{name}").into(),
            Err(Wrong::Unknown) => {
                let first = path.split_once("::").map_or(path, |p| p.0);
                if matches!(home, 0 | NOWHERE) && !matches!(first, "crate" | "self" | "super") || is_built_in(first) { return path.into() }
                // Here it means what it does everywhere, whatever the root of the file has of this name.
                if names::is_prelude(first) && let Some(whole) = names::item_of(first) { return format!("{whole}{}", &path[first.len()..]).into() }
                format!("?{SEP}{path}").into()
            }
        }
    }
    /// Does this path lead to a struct whose constructor it does not have?
    pub fn is_bare(&self, home: u16, path: &str) -> bool { self.found(home, path, false).is_ok_and(|f| f.2) }
    /// Does a `*` bring anything to any module?
    pub fn any_star(&self) -> bool { self.stars }
    /// Can the functions of this trait be called as methods in `home`? `is` says whether a name means it.
    pub fn brings(&self, home: u16, is: impl Fn(&str) -> bool) -> bool {
        self.list[if home == NOWHERE { 0 } else { home as usize }].names.iter().any(|n| !n.vague && matches!(&n.is, Is::Item(i) if is(i)))
    }
    /// Does rustc bring one here of which `is` holds, or another of the same name? It takes the first that it finds, and warns.
    pub fn may_bring(&self, home: u16, is: impl Fn(&str) -> bool) -> bool { let home = if home == NOWHERE { 0 } else { home }; self.unclear.iter().any(|u| u.0 == home && is(&u.2)) }
    /// The same for the last name of a path.
    pub fn may_mean(&self, home: u16, path: &str, is: impl Fn(&str) -> bool) -> bool {
        if self.unclear.is_empty() { return false }
        let (at, name) = path.rsplit_once("::").map_or((Some(home), path), |(m, n)| (match self.find(home, m, true) { Ok(Is::Module(m)) => Some(m), _ => None }, n));
        self.unclear.iter().any(|u| Some(u.0) == at && *u.1 == *name && is(&u.2))
    }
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
        let same = |a: &Name, b: &Name| a.star == b.star && a.vague == b.vague && a.bare == b.bare && place(a.seen, b.seen) && match (&a.is, &b.is) {
            (Is::Item(a), Is::Item(b)) => a == b, (Is::Module(a), Is::Module(b)) => place(*a, *b), _ => false };
        for (m, to) in self.list.iter().zip(&to) {
            // What stands in a module that only one of them has is new itself.
            let Some(to) = to else { continue };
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
        let mut hidden = vec![];
        differ(&self.hidden, &other.hidden, &mut hidden);
        out.names.extend(hidden.iter().map(|h| crate::written::last(h).into()));
        differ(&self.homes, &other.homes, &mut out.moved);
        for (a, b, to) in [(self, other, Some(&to)), (other, self, None)] {
            if a.unclear == b.unclear && to.is_none_or(|to| to.iter().enumerate().all(|(i, t)| *t == Some(i as u16))) { continue }
            let there: std::collections::HashSet<(&str, &str, &str)> = b.unclear.iter().map(|u| (&*b.list[u.0 as usize].path, &*u.1, &*u.2)).collect();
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
/// Is this item declared with this name?
fn is_own(item: &str, name: &str) -> bool { short(item) == name }
/// Names that the compiler itself knows.
fn is_built_in(name: &str) -> bool {
    crate::item::prim(name.as_bytes()).is_some() || matches!(name, "String" | "str" | "Vec" | "Option" | "Result" | "Some" | "None" | "Ok" | "Err" | "Self")
}

/// Say it if an error comes from a name that is not known in its module, and leave the modules out of all names.
pub fn explain(mut diags: Vec<Diag>) -> Vec<Diag> {
    for d in &mut diags {
        if !d.message.contains(SEP) && d.fix.as_ref().is_none_or(|f| !f.replacement.contains(SEP)) { continue }
        for (mark, code, say) in [("?private", "private", "is private: only the module that it stands in, and those in that, can use it; write `pub` before it"),
            ("?vague", "ambiguous", "is brought in by more than one `*`; write out in the `use` which one is meant"), ("?module", "not-a-value", "is a module")] {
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

/// What the first reading of a file finds.
#[derive(Default)]
pub struct Draft {
    /// The path of a module, that around it, from where it is seen, and its name.
    pub modules: Vec<(String, u16, u16, String)>,
    /// `home`, the short name, that of the item, and from where it is seen.
    pub items: Vec<(u16, String, String, u16)>,
    pub imports: Vec<Brought>,
    /// The paths of the modules.
    pub known: std::collections::HashSet<String>,
}
/// What a `use` brings to the module `home`. `seen`: as in `Name`. `testing`: only for tests.
pub struct Brought { pub home: u16, pub is: Import, pub seen: u16, pub testing: bool }
/// Others than tests ask for something that is there only for them.
pub fn only_for_tests(item: &Item, at: (u32, u32)) -> Diag {
    diag("only-for-tests", at.0, at.1, format!("`{}` is there only for tests, because of `#[{}]`, so only tests can use it", short(&item.name), if item.is_test { "test" } else { "cfg(test)" }))
}
impl Draft {
    /// The table of all names. `items`: what was found, to look up variants.
    pub fn build(self, items: &[Item], src: &str, diags: &mut Vec<Diag>) -> Modules {
        let mut all = Modules::default();
        for (path, up, ..) in &self.modules { all.list.push(Module { path: (**path).into(), up: *up, names: vec![] }) }
        all.stars = self.imports.iter().any(|i| i.is.name.is_empty());
        all.order = (0..all.list.len() as u16).collect();
        all.order.sort_by(|&a, &b| all.list[a as usize].path.cmp(&all.list[b as usize].path));
        let mut put = |m: u16, name: &str, is: Is, seen: u16| all.list[m as usize].names.push(Name { name: name.into(), is, seen, star: false, vague: false, bare: false });
        for (i, (_, up, seen, name)) in self.modules.iter().enumerate().skip(1) { put(*up, name, Is::Module(i as u16), *seen) }
        for (home, name, whole, seen) in &self.items { put(*home, name, Is::Item((**whole).into()), *seen) }
        for m in &mut all.list { m.names.sort_by(|a, b| a.name.cmp(&b.name)) }
        // The first of each name.
        let mut by_name: HashMap<&str, &Item> = HashMap::with_capacity(items.len());
        for i in items { by_name.entry(&i.name).or_insert(i); }
        let variants = |of: &str| match by_name.get(of).map(|i| &i.sig) { Some(Sig::Struct(s)) => s.variants.as_deref(), _ => None };
        let starred = |i: &Import| src.as_bytes()[i.at.0 as usize] == b'*';
        // What one brings may be what another begins with. What is written out comes first, for it hides what a `*` brings.
        // `changed`: the step in which each module got its last name. `copied`: what a `*` brought, and in which step.
        let (mut step, mut changed, mut copied, mut stars, mut late, mut again) = (0u32, vec![0u32; all.list.len()], vec![(0u16, 0u32); self.imports.len()], false, false, 3);
        // `first`: from where that is seen which a `use` finds first.
        let mut first = vec![[None::<u16>; 2]; self.imports.len()];
        for _ in 0..4 * self.imports.len() + 8 {
            let mut more = false;
            for (k, Brought { home, is: i, seen, .. }) in self.imports.iter().enumerate() {
                let before = std::mem::take(&mut more);
                step += 1;
                if i.name.is_empty() {
                    if !stars { more = before; continue }
                    match all.find(*home, &i.path, true) {
                        Ok(Is::Module(m)) => if copied[k].1 == 0 || copied[k].0 != m || changed[m as usize] > copied[k].1 {
                            copied[k] = (m, step);
                            more = all.copy(*home, m, *seen);
                        },
                        Ok(Is::Item(of)) if of.starts_with("std::") => for n in names::inside(&of) { more |= all.bring(*home, n, Is::Item(format!("{of}::{n}").into()), *seen, true) },
                        Ok(Is::Item(of)) => for v in variants(&of).into_iter().flatten() {
                            more |= all.bring(*home, &v.name, Is::Item(format!("{of}::{}", v.name).into()), *seen, true);
                        },
                        Err(_) => {}
                    }
                } else { for module in [false, true] {
                    if let Ok((is, at, _)) = all.found(*home, &i.path, module) && matches!(is, Is::Module(_)) == module {
                        // Later it may find itself.
                        first[k][module as usize].get_or_insert(at);
                        // Any number of traits can be brought in without a name.
                        let name = if &*i.name == "_" { names::nameless(&i.path) } else { i.name.to_string() };
                        let old = all.named(*home, &name, module).filter(|o| o.star && o.is != is).is_some();
                        let new = all.bring(*home, &name, is, *seen, starred(i));
                        (more, late) = (more | new, late | (old && new && !starred(i)));
                    }
                } }
                if more { changed[*home as usize] = step }
                more |= before;
            }
            if more { continue }
            if !stars { stars = true; continue }
            // Something else was hidden only after a `*` had brought it to others: they begin again.
            if !std::mem::take(&mut late) || again == 0 { break }
            again -= 1;
            for m in &mut all.list { m.names.retain(|n| !n.star) }
            copied.fill((0, 0));
        }
        // What stands behind the names that are not clear. One of them may be brought on by another `*`.
        while all.stars && all.list.iter().any(|m| m.names.iter().any(|n| n.vague)) {
            let mut more = vec![];
            for Brought { home, is: i, .. } in &self.imports {
                let vague = |name: &str| all.named(*home, name, false).is_some_and(|n| n.vague);
                let mut put = |name: &str, is: &Is| if let Is::Item(is) = is && vague(name) { more.push((*home, name.into(), is.clone())) };
                match all.find(*home, &i.path, i.name.is_empty()) {
                    Ok(Is::Module(m)) if i.name.is_empty() && m != *home => for n in all.all(*home, m).filter(|n| matches!(n.is, Is::Item(_))) {
                        if n.vague { for u in all.unclear.iter().filter(|u| u.0 == m && u.1 == n.name) { put(&n.name, &Is::Item(u.2.clone())) } } else { put(&n.name, &n.is) }
                    },
                    Ok(Is::Item(of)) if i.name.is_empty() && of.starts_with("std::") => for n in names::inside(&of) { put(n, &Is::Item(format!("{of}::{n}").into())) },
                    Ok(is @ Is::Item(_)) if starred(i) => put(&i.name, &is),
                    _ => {}
                }
            }
            more.sort_unstable();
            more.dedup();
            if more == all.unclear { break }
            all.unclear = more;
        }
        // Structs with fields that only their module sees, and that.
        let closed: HashMap<&str, u16> = if self.imports.is_empty() { HashMap::new() } else {
            by_name.values().filter(|i| matches!(&i.sig, Sig::Struct(s) if s.is_closed())).map(|i| (&*i.name, all.home_of(&i.name))).collect()
        };
        for _ in 0..if closed.is_empty() { 0 } else { self.imports.len() + 1 } {
            // One that brings it with the constructor is enough.
            let mut bare: HashMap<(u16, Arc<str>), bool> = HashMap::new();
            for Brought { home, is: i, .. } in &self.imports {
                let mut put = |name: Arc<str>, is: &Is, lost: bool| if let Is::Item(it) = is && let Some(at) = closed.get(&**it) {
                    *bare.entry((*home, name)).or_insert(true) &= lost || !all.sees(*home, *at);
                };
                if !i.name.is_empty() { if let Ok((is, _, lost)) = all.found(*home, &i.path, false) { put((*i.name).into(), &is, lost) } }
                else if let Ok(Is::Module(m)) = all.find(*home, &i.path, true) { if m != *home { for n in all.all(*home, m) { put(n.name.clone(), &n.is, n.bare) } } }
            }
            let mut more = false;
            for ((home, name), lost) in bare {
                let list = &mut all.list[home as usize].names;
                let from = list.partition_point(|n| n.name < name);
                // Its own struct has it, whatever a `*` brings.
                for n in list[from..].iter_mut().take_while(|n| n.name == name).filter(|n| matches!(&n.is, Is::Item(i) if closed.contains_key(&**i) && (n.star || home != closed[&**i] || !is_own(i, &name)))) { more |= n.bare != lost; n.bare = lost }
            }
            if !more { break }
        }
        for (k, Brought { home, is: i, seen, testing }) in self.imports.iter().enumerate() {
            let mut bad = |code, m: String| diags.push(diag(code, i.at.0, i.at.1, m));
            let name = crate::written::last(&i.path);
            let found = all.found(*home, &i.path, i.name.is_empty());
            // What a `use` brought is passed on no further than that says.
            let too_far = |at: u16| !i.name.is_empty() && !starred(i) && !all.covers(at, *seen);
            if let Ok((is, at, _)) = &found && match is { Is::Item(is) => !is.contains("::") || is.starts_with("std"), Is::Module(m) => *m != 0 } && too_far(first[k][matches!(is, Is::Module(_)) as usize].unwrap_or(*at)) {
                bad("private", format!("`{name}` is private, so it cannot be brought in with more `pub` than that"));
                continue;
            }
            match found.map(|f| f.0) {
                Err(Wrong::Private(n)) => bad("private", format!("`{n}` is private: only the module that it stands in, and those in that, can use it; write `pub` before it")),
                Err(Wrong::Vague(n)) => bad("ambiguous", format!("`{n}` is brought in by more than one `*`; write out which one is meant")),
                Err(Wrong::Unknown) => bad("unknown-path", format!("there is no `{}` here", i.path)),
                Ok(Is::Module(_)) => {}
                Ok(Is::Item(is)) if is.starts_with("std") => if !names::exists(&is) {
                    match crate::rust_names::lacking(&is) { Some(m) => bad("unsupported", m.into()), None => bad("unknown-path", format!("there is no `{is}` in the library of Rust")) }
                },
                Ok(Is::Item(is)) => {
                    let (of, rest) = is.split_once("::").map_or((&*is, ""), |(a, b)| (a, b));
                    if !testing && let Some(it) = by_name.get(of).filter(|i| i.testing) { diags.push(only_for_tests(it, i.at)); continue }
                    let variants = variants(of);
                    if i.name.is_empty() && !rest.is_empty() || i.name.is_empty() && variants.is_none() || !rest.is_empty() && !variants.is_some_and(|v| v.iter().any(|v| *v.name == *rest)) {
                        bad("unknown-path", format!("there is no `{}` here", i.path));
                        continue;
                    }
                    let home_of = all.home_of(of);
                    let own = all.named(home_of, short(of), false);
                    if let Some(n) = own && too_far(n.seen) {
                        bad("private", format!("`{name}` is private, so it cannot be brought in with more `pub` than that"));
                    }
                }
            }
        }
        // Two things of one name. rustc keeps the names of types apart from those of values.
        let mut own: HashMap<(u16, &str), &str> = HashMap::with_capacity(if self.imports.is_empty() { 0 } else { self.items.len() });
        if !self.imports.is_empty() { for (home, name, whole, _) in &self.items { own.entry((*home, name)).or_insert(whole); } }
        let inside: std::collections::HashSet<(u16, &str)> = self.modules.iter().skip(1).map(|m| (m.1, &*m.3)).collect();
        let is_type = |name: &str| by_name.get(name).is_some_and(|i| matches!(i.sig, Sig::Struct(_) | Sig::Trait(_) | Sig::Alias(_)));
        for (k, Brought { home, is: i, .. }) in self.imports.iter().enumerate().filter(|i| !starred(&i.1.is) && &*i.1.is.name != "_") {
            let of = |i: &Import, module: bool| all.find(*home, &i.path, module).ok().filter(|is| matches!(is, Is::Module(_)) == module);
            let earlier = |m: bool| self.imports[..k].iter().filter(|o| o.home == *home && o.is.name == i.name && !starred(&o.is)).find_map(|o| of(&o.is, m));
            let twice = of(i, true).is_some() && (earlier(true).is_some() || inside.contains(&(*home, &*i.name)));
            let own = || own.get(&(*home, &*i.name)).map(|o| Is::Item((**o).into()));
            if twice { diags.push(diag("duplicate-name", i.at.0, i.at.1, format!("`{}` is defined more than once", i.name))) }
            else if let (Some(Is::Item(a)), Some(Is::Item(b))) = (of(i, false), earlier(false).or_else(own)) {
                diags.push(if a.starts_with("std::") || b.starts_with("std::") || is_type(&a) == is_type(&b) { diag("duplicate-name", i.at.0, i.at.1, format!("`{}` is defined more than once", i.name)) }
                    else { diag("unsupported", i.at.0, i.at.1, format!("`{}` is both a type and something else here; use different names", i.name)) });
            }
        }
        // A module is a type to rustc.
        for (home, name, whole, _) in &self.items {
            if inside.contains(&(*home, &**name)) && is_type(whole) { let at = by_name.get(&**whole).map_or(0, |i| i.start); diags.push(diag("duplicate-name", at, at + 1, format!("`{name}` is defined more than once"))) }
        }
        all
    }
}
impl Modules {
    /// Is everything that can see `b` able to see `a` too?
    fn covers(&self, a: u16, b: u16) -> bool { a == PUBLIC || b != PUBLIC && self.sees(b, a) }
    fn narrow(&self, a: u16, b: u16) -> u16 { if self.covers(a, b) { b } else { a } }
    /// Add all that a `*` after the module `from` brings to `home`. False if it is there.
    fn copy(&mut self, home: u16, from: u16, seen: u16) -> bool {
        if home == from { return false }
        let mut list = std::mem::take(&mut self.list[home as usize].names);
        let (mut at, mut added, mut more) = (0, Vec::<Name>::new(), false);
        for n in self.all(home, from).filter(|n| &*n.name != "_") {
            let is_it = |o: &Name| o.name == n.name && matches!(o.is, Is::Module(_)) == matches!(n.is, Is::Module(_));
            at += list[at..].partition_point(|o| o.name < n.name);
            let end = at + list[at..].iter().take_while(|o| o.name == n.name).count();
            let old = list[at..end].iter_mut().find(|o| is_it(o)).or_else(|| added.last_mut().filter(|o| is_it(o)));
            match old {
                None => added.push(Name { seen: self.narrow(n.seen, seen), star: true, ..n.clone() }),
                // The same twice is seen wherever one of them is.
                Some(old) => if old.star && !old.vague {
                    let at = self.narrow(n.seen, seen);
                    if n.vague || old.is != n.is { (old.vague, more) = (true, true) } else if !self.covers(old.seen, at) { (old.seen, more) = (at, true) }
                },
            }
        }
        more |= !added.is_empty();
        if !added.is_empty() { list.append(&mut added); list.sort_by(|a, b| a.name.cmp(&b.name)) }
        self.list[home as usize].names = list;
        more
    }
    /// Add what a `use` brings. False if it is there.
    fn bring(&mut self, home: u16, name: &str, is: Is, seen: u16, star: bool) -> bool {
        let module = matches!(is, Is::Module(_));
        let list = &mut self.list[home as usize].names;
        let from = list.partition_point(|n| *n.name < *name);
        let same = list[from..].iter().take_while(|n| *n.name == *name).position(|n| matches!(n.is, Is::Module(_)) == module).map(|i| from + i);
        let new = Name { name: name.into(), is, seen, star, vague: false, bare: false };
        let Some(old) = same.map(|i| list[i].clone()) else { list.insert(from, new); return true };
        if old.star && !star { list[same.unwrap()] = new; return true }
        if star {
            if !old.star || old.vague { return false }
            // The same twice is seen wherever one of them is.
            let more = old.is != new.is || !self.covers(old.seen, seen);
            let at = &mut self.list[home as usize].names[same.unwrap()];
            if old.is != new.is { at.vague = true } else if more { at.seen = seen }
            return more;
        }
        // Two that are written out: the caller reports what is there twice.
        if list[from..].iter().take_while(|n| *n.name == *name).any(|n| n.is == new.is) { return false }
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
            let mut at = if *at == PUBLIC { 0 } else { *at };
            let owner = crate::owner(&item.name);
            if !owner.is_empty() && !owner.starts_with('<') { at = self.narrow(of_item(owner), at) }
            let mut worst = None;
            let mut look = |t: &Type| t.walk(&mut |t| {
                if let Some(name) = name_in(t) && !self.covers(of_item(name), at) { worst = Some(short(name).to_string()) }
            });
            match &item.sig {
                Sig::Fn(_) if owner.starts_with('<') => continue,
                Sig::Fn(f) => {
                    for t in f.params.iter().chain([&f.ret]) { look(t) }
                    for t in f.generics.iter().flat_map(|g| g.opaque.iter().flatten()).flat_map(TraitRef::parts) { look(t) }
                }
                Sig::Struct(s) => for f in s.fields.iter().filter(|f| f.public).chain(s.variants.iter().flatten().flat_map(|v| &v.fields)) { look(&f.ty) },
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
