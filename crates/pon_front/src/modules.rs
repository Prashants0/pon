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
}
/// `path`: as in the names of its items. `up`: the module around it. The names are in order.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Module { pub path: Box<str>, pub up: u16, pub names: Vec<Name> }
/// Something that a name means. `seen`: the module in and below which it is known. `star`: a `*` brought
/// it, so that others hide it. `vague`: several did, and it is not the same.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Name { pub name: Box<str>, pub is: Is, pub seen: u16, pub star: bool, pub vague: bool }
/// The name of an item or a path in the library, or a module.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Is { Item(Box<str>), Module(u16) }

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
        let path = name.rfind(SEP).map_or("", |i| &name[..i]);
        self.list.iter().position(|m| *m.path == *path).unwrap_or(0) as u16
    }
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
    pub fn find(&self, home: u16, path: &str, module: bool) -> Result<Is, Wrong> {
        let (mut at, mut rest) = self.begin(home, path)?;
        if rest.is_empty() { return at.map(Is::Module).ok_or(Wrong::Unknown) }
        loop {
            let (first, more) = rest.split_once("::").map_or((rest, None), |(a, b)| (a, Some(b)));
            let m = at.unwrap_or(if home == NOWHERE { 0 } else { home });
            let wants = more.is_some() || module;
            let Some(found) = self.named(m, first, wants).or_else(|| self.named(m, first, !wants)) else {
                if at.is_some() || !matches!(first, "std" | "core" | "alloc") { return Err(Wrong::Unknown) }
                return Ok(Is::Item(more.map_or("std".into(), |r| format!("std::{r}")).into()));
            };
            if !self.sees(home, found.seen) { return Err(Wrong::Private(first.into())) }
            if found.vague { return Err(Wrong::Vague(first.into())) }
            match (&found.is, more) {
                (Is::Module(m), Some(more)) => (at, rest) = (Some(*m), more),
                (is, None) => return Ok(is.clone()),
                (Is::Item(is), Some(more)) => return Ok(Is::Item(format!("{is}::{more}").into())),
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
    /// Can the functions of this trait be called as methods in `home`? `is` says whether a name means it.
    pub fn brings(&self, home: u16, is: impl Fn(&str) -> bool) -> bool {
        self.list[if home == NOWHERE { 0 } else { home as usize }].names.iter().any(|n| matches!(&n.is, Is::Item(i) if is(i)))
    }
    /// All that a `*` after a module brings to `home`.
    pub fn all(&self, home: u16, of: u16) -> impl Iterator<Item = &Name> { self.list[of as usize].names.iter().filter(move |n| self.sees(home, n.seen)) }
}
/// The item that a type is named after.
pub fn name_in(t: &Type) -> Option<&str> {
    match t { Type::Named(n) => Some(n), Type::Of(o) => Some(&o.name), Type::Dyn(d) => Some(&d.0.name), _ => None }
}
/// Names that the compiler itself knows.
pub(crate) fn is_built_in(name: &str) -> bool {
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
        let mut put = |m: u16, name: &str, is: Is, seen: u16| {
            let list = &mut all.list[m as usize].names;
            let at = list.partition_point(|n| *n.name <= *name);
            list.insert(at, Name { name: name.into(), is, seen, star: false, vague: false });
        };
        for (i, (_, up, seen, name)) in self.modules.iter().enumerate().skip(1) { put(*up, name, Is::Module(i as u16), *seen) }
        for (home, name, whole, seen) in &self.items { put(*home, name, Is::Item((**whole).into()), *seen) }
        let variants = |of: &str| match items.iter().find(|i| i.name == of).map(|i| &i.sig) { Some(Sig::Struct(s)) => s.variants.as_deref(), _ => None };
        let starred = |i: &Import| src.as_bytes()[i.at.0 as usize] == b'*';
        // What one brings may be what another begins with.
        for _ in 0..self.imports.len() + 2 {
            let mut more = false;
            for Brought { home, is: i, seen, .. } in &self.imports {
                if i.name.is_empty() {
                    match all.find(*home, &i.path, true) {
                        Ok(Is::Module(m)) => {
                            let found: Vec<Name> = all.all(*home, m).filter(|n| &*n.name != "_").cloned().collect();
                            for n in found { let seen = all.narrow(n.seen, *seen); more |= all.bring(*home, &n.name, n.is, seen, true, n.vague) }
                        }
                        Ok(Is::Item(of)) if of.starts_with("std::") => for n in names::inside(&of) { more |= all.bring(*home, n, Is::Item(format!("{of}::{n}").into()), *seen, true, false) },
                        Ok(Is::Item(of)) => for v in variants(&of).into_iter().flatten() {
                            more |= all.bring(*home, &v.name, Is::Item(format!("{of}::{}", v.name).into()), *seen, true, false);
                        },
                        Err(_) => {}
                    }
                    continue;
                }
                for module in [false, true] {
                    if let Ok(is) = all.find(*home, &i.path, module) && matches!(is, Is::Module(_)) == module {
                        // Any number of traits can be brought in without a name.
                        let name = if &*i.name == "_" { names::nameless(&i.path) } else { i.name.to_string() };
                        more |= all.bring(*home, &name, is, *seen, starred(i), false);
                    }
                }
            }
            if !more { break }
        }
        for Brought { home, is: i, seen, testing } in &self.imports {
            let mut bad = |code, m: String| diags.push(diag(code, i.at.0, i.at.1, m));
            let name = crate::written::last(&i.path);
            match all.find(*home, &i.path, i.name.is_empty()) {
                Err(Wrong::Private(n)) => bad("private", format!("`{n}` is private: only the module that it stands in, and those in that, can use it; write `pub` before it")),
                Err(Wrong::Vague(n)) => bad("ambiguous", format!("`{n}` is brought in by more than one `*`; write out which one is meant")),
                Err(Wrong::Unknown) => bad("unknown-path", format!("there is no `{}` here", i.path)),
                Ok(Is::Module(m)) => {
                    let of = &all.list[m as usize];
                    if !i.name.is_empty() && m != 0 && let Some(n) = all.named(of.up, short(&of.path), true) && !all.covers(n.seen, *seen) { bad("private", format!("`{name}` is private, so it cannot be brought in with more `pub` than that")) }
                }
                Ok(Is::Item(is)) if is.starts_with("std") => if !names::exists(&is) {
                    match crate::rust_names::lacking(&is) { Some(m) => bad("unsupported", m.into()), None => bad("unknown-path", format!("there is no `{is}` in the library of Rust")) }
                },
                Ok(Is::Item(is)) => {
                    let (of, rest) = is.split_once("::").map_or((&*is, ""), |(a, b)| (a, b));
                    if !testing && let Some(it) = items.iter().find(|k| k.testing && k.name == of) { diags.push(only_for_tests(it, i.at)); continue }
                    let variants = variants(of);
                    if i.name.is_empty() && !rest.is_empty() || i.name.is_empty() && variants.is_none() || !rest.is_empty() && !variants.is_some_and(|v| v.iter().any(|v| *v.name == *rest)) {
                        bad("unknown-path", format!("there is no `{}` here", i.path));
                        continue;
                    }
                    let home_of = all.home_of(of);
                    let own = all.named(home_of, short(of), false);
                    if !i.name.is_empty() && !starred(i) && let Some(n) = own && !all.covers(n.seen, *seen) {
                        bad("private", format!("`{name}` is private, so it cannot be brought in with more `pub` than that"));
                    }
                }
            }
        }
        // Two things of one name. rustc keeps the names of types apart from those of values.
        let is_type = |name: &str| items.iter().find(|k| k.name == name).is_some_and(|i| matches!(i.sig, Sig::Struct(_) | Sig::Trait(_) | Sig::Alias(_)));
        for (k, Brought { home, is: i, .. }) in self.imports.iter().enumerate().filter(|i| !starred(&i.1.is) && &*i.1.is.name != "_") {
            let of = |i: &Import, module: bool| all.find(*home, &i.path, module).ok().filter(|is| matches!(is, Is::Module(_)) == module);
            let earlier = |m: bool| self.imports[..k].iter().filter(|o| o.home == *home && o.is.name == i.name && !starred(&o.is)).find_map(|o| of(&o.is, m));
            let twice = of(i, true).is_some() && (earlier(true).is_some() || self.modules.iter().skip(1).any(|o| o.1 == *home && *o.3 == *i.name));
            let own = || self.items.iter().find(|o| o.0 == *home && *o.1 == *i.name).map(|o| Is::Item((*o.2).into()));
            if twice { diags.push(diag("duplicate-name", i.at.0, i.at.1, format!("`{}` is defined more than once", i.name))) }
            else if let (Some(Is::Item(a)), Some(Is::Item(b))) = (of(i, false), earlier(false).or_else(own)) {
                diags.push(if a.starts_with("std::") || b.starts_with("std::") || is_type(&a) == is_type(&b) { diag("duplicate-name", i.at.0, i.at.1, format!("`{}` is defined more than once", i.name)) }
                    else { diag("unsupported", i.at.0, i.at.1, format!("`{}` is both a type and something else here; use different names", i.name)) });
            }
        }
        // A module is a type to rustc.
        for (home, name, whole, _) in &self.items {
            if self.modules.iter().skip(1).any(|m| m.1 == *home && m.3 == *name) && is_type(whole) { let at = items.iter().find(|i| i.name == *whole).map_or(0, |i| i.start); diags.push(diag("duplicate-name", at, at + 1, format!("`{name}` is defined more than once"))) }
        }
        all
    }
}
impl Modules {
    /// The names that something else is meant by in `to`, or that others can see there, and what they lead to in both.
    /// None if the modules themselves are not the same.
    pub fn moved(&self, to: &Modules) -> Option<Vec<(String, Is)>> {
        if self.list.len() != to.list.len() || self.list.iter().zip(&to.list).any(|(a, b)| a.path != b.path || a.up != b.up) { return None }
        // What stands in another module now sees other names.
        if self.homes.iter().any(|h| to.homes.binary_search_by(|o| o.0.cmp(&h.0)).is_ok_and(|i| to.homes[i].1 != h.1)) { return None }
        let mut out = vec![];
        for (a, b) in self.list.iter().zip(&to.list).filter(|(a, b)| a.names != b.names) {
            let has = |list: &[Name], n: &Name| list[list.partition_point(|o| *o.name < *n.name)..].iter().take_while(|o| o.name == n.name).any(|o| o == n);
            out.extend(a.names.iter().filter(|n| !has(&b.names, n)).chain(b.names.iter().filter(|n| !has(&a.names, n))).map(|n| (n.name.to_string(), n.is.clone())));
        }
        let has = |list: &[(Box<str>, u16)], h: &(Box<str>, u16)| list.binary_search_by(|o| o.0.cmp(&h.0)).is_ok_and(|i| list[i].1 == h.1);
        let hidden = self.hidden.iter().filter(|h| !has(&to.hidden, h)).chain(to.hidden.iter().filter(|h| !has(&self.hidden, h)));
        out.extend(hidden.map(|h| (h.0.rsplit("::").next().unwrap_or("").to_string(), Is::Module(0))));
        Some(out)
    }
    /// Is everything that can see `b` able to see `a` too?
    fn covers(&self, a: u16, b: u16) -> bool { a == PUBLIC || b != PUBLIC && self.sees(b, a) }
    fn narrow(&self, a: u16, b: u16) -> u16 { if self.covers(a, b) { b } else { a } }
    /// Add what a `use` brings. False if it is there.
    fn bring(&mut self, home: u16, name: &str, is: Is, seen: u16, star: bool, vague: bool) -> bool {
        let module = matches!(is, Is::Module(_));
        let list = &mut self.list[home as usize].names;
        let from = list.partition_point(|n| *n.name < *name);
        let same = list[from..].iter().take_while(|n| *n.name == *name).position(|n| matches!(n.is, Is::Module(_)) == module).map(|i| from + i);
        let new = Name { name: name.into(), is, seen, star, vague };
        match same.map(|i| &mut list[i]) {
            None => { list.insert(from, new); true }
            Some(old) if old.star && !star => { *old = new; true }
            Some(old) if !old.star && star || old.is == new.is && old.star => {
                // The same thing twice can be seen wherever one of them can.
                false
            }
            Some(old) if old.star => { let was = std::mem::replace(&mut old.vague, true); !was }
            Some(old) if old.is == new.is && old.seen == new.seen => false,
            Some(_) => {
                // Two that are written out: the caller reports what is there twice.
                if list[from..].iter().take_while(|n| *n.name == *name).any(|n| n.is == new.is) { return false }
                list.insert(from, new);
                true
            }
        }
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
