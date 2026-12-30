//! Macros in a program of several files.
//!
//! A file is read where its `mod name;` stands. It knows the macros that are known there, and with `#[macro_use]` they know its
//! own after it. Those with a path are known from the place on where they get it, in the order of this reading.
//!
//! What a file became is kept with all that it depends on: its text, the macros it was given (`Env`), and those that were known after
//! each file it asks for. If all of this is as before, so is the result. For that a macro has the same number as long as its
//! definition is the same. A file is not read at all if no name of a macro stands in it and it asks for no other file.
use super::*;
use crate::files::Crates;
use std::{cell::RefCell, sync::Arc};

/// The expansion around a definition that was made by a macro of another file. It is around nothing here.
pub(super) const ELSEWHERE: u32 = u32::MAX;
/// The rules of a macro that a macro made, for other files: without contexts, which mean nothing there. None if they had more than one.
pub(super) type Abroad = Option<Rc<Vec<Rule>>>;

/// A file as the caller has it.
pub struct Given<'a> {
    pub text: &'a str,
    /// Its name, for `file!()`, and its folder, for `include_str!`.
    pub name: &'a str,
    pub folder: Option<std::path::PathBuf>,
    /// See `Outside`, for its crate.
    pub cargo: &'a [(Box<str>, Box<str>)],
    /// For each `mod name;` that has a file: the place of the name, and which one.
    pub asks: Vec<(u32, usize)>,
}

/// The macros known at some place.
#[derive(Clone, Default)]
struct Env { defs: Rc<Vec<Def>>, paths: Rc<HashMap<String, Known>>, modules: Rc<HashMap<String, String>>, crates: Rc<Names> }
/// For each crate, by the module around all in it, what it calls the others, and which one that is; none if something else in it may
/// have the name too.
#[derive(Default, PartialEq)]
pub(super) struct Names(Vec<(Box<str>, Vec<(Box<str>, Option<Rc<str>>)>)>);
impl Names {
    pub(super) fn of(&self, root: &str, name: &str) -> Option<Option<&str>> { self.0.iter().find(|c| *c.0 == *root)?.1.iter().find(|n| *n.0 == *name).map(|n| n.1.as_deref()) }
    /// `own`: the files of each crate.
    fn new(crates: &Crates, own: &[Vec<&str>]) -> Names {
        let taken = |k: usize, name: &str| own[k].iter().any(|t| at(t, name).any(|i| {
            let (before, after) = (t[..i].trim_end(), t[i + name.len()..].trim_start());
            matches!(words(before).last(), Some("mod" | "struct" | "enum" | "union" | "trait" | "type" | "as")) && before.ends_with(word) || (before.ends_with(['{', ',', '*', '/', '$']) || before.ends_with("::") && !before.trim_end_matches(':').trim_end().ends_with("use")) && !after.starts_with("::")
        }));
        let roots = std::iter::once("").chain(crates.others.iter().map(|o| &*o.0));
        Names(roots.zip(&crates.names).enumerate().map(|(k, (root, names))| (root.into(), names.iter().map(|(n, of)| (n.clone(), (!taken(k, n)).then(|| (*crates.others[*of as usize].0).into()))).collect())).collect())
    }
}
impl Def {
    fn is(&self, o: &Def) -> bool {
        (self.id, self.within, self.test, self.exported, self.used, self.blocks) == (o.id, o.within, o.test, o.exported, o.used, o.blocks) && self.name == o.name && self.home == o.home
    }
    /// As other files know it.
    fn elsewhere(&mut self) {
        if matches!(self.within, 0 | ELSEWHERE) { return }
        self.within = ELSEWHERE;
        if let Some(Some(rules)) = &self.abroad { self.rules = rules.clone() }
    }
}
impl Env {
    fn is(&self, o: &Env) -> bool {
        (Rc::ptr_eq(&self.defs, &o.defs) || self.defs.len() == o.defs.len() && self.defs.iter().zip(&*o.defs).all(|(a, b)| a.is(b)))
            && (Rc::ptr_eq(&self.crates, &o.crates) || self.crates == o.crates)
            && (Rc::ptr_eq(&self.modules, &o.modules) || self.modules == o.modules)
            && (Rc::ptr_eq(&self.paths, &o.paths) || self.paths.len() == o.paths.len() && self.paths.iter().all(|(k, a)| o.paths.get(k).is_some_and(|b| a.def.is(&b.def) && a.seen_in == b.seen_in)))
    }
}

/// What a file said besides its text.
#[derive(Default)]
pub(super) struct Told {
    /// It asked for a file or a variable, which can be another one the next time.
    pub outside: bool,
    /// The files that it asked for: where, what each was given, and what was known after it.
    children: Vec<(u32, Way, Env, Env)>,
    /// Its definitions: the text of each, and what `Expanded::ids` has for it.
    own: Vec<(Rc<str>, Rc<str>)>,
    /// Is something with this name declared where that module is? Without a name: does a `*` bring something there?
    declared: Vec<Asked>,
}
/// `after`: how many of `children` were read before, as a file is only known from then on.
struct Asked { after: usize, module: Vec<Rc<str>>, name: Option<Rc<str>>, is: bool }
/// How a file is asked for: its module, whether only for tests, and whether its macros are known after it.
#[derive(Clone, PartialEq)]
struct Way { module: Vec<Rc<str>>, testing: bool, uses: bool }

pub(super) type Taken = ((String, Rc<str>, u32), (u32, u32));
pub(super) type Unread = (Vec<Rc<str>>, Vec<Rc<str>>, (u32, u32));
/// What a file became.
struct Entry { text: Box<str>, name: Box<str>, way: Way, env: Env, out: Env, told: Told, taken: Vec<Taken>, unread: Vec<Unread>, made: Option<(Rc<str>, Arc<Map>)> }

/// What the text of a file says at a glance.
#[derive(Default)]
struct Profile {
    text: Box<str>,
    /// It has a definition, or a macro that `builtins` knows, or marks.
    calls: bool,
    defines: Vec<Box<str>>,
    /// `a as b` in a `use`.
    renames: Vec<(Box<str>, Box<str>)>,
    /// A macro makes names of macros here, so any word can be one.
    any: bool,
}
fn word(c: char) -> bool { c == '_' || c.is_alphanumeric() }
fn words(s: &str) -> impl Iterator<Item = &str> { s.split(|c: char| !word(c)).filter(|w| !w.is_empty()) }
/// Can a `use` with `*` be in it?
fn star(text: &str) -> bool { ["::*", "{*", " *}", ", *"].iter().any(|s| text.contains(s)) }
/// Where this word stands.
fn at<'t>(text: &'t str, name: &'t str) -> impl Iterator<Item = usize> + 't {
    text.match_indices(name).map(|m| m.0).filter(move |&i| !text[..i].ends_with(word) && !text[i + name.len()..].starts_with(word))
}
impl Profile {
    fn of(text: &str) -> Profile {
        let mut p = Profile { text: text.into(), calls: may_define(text) || text.contains(CRATE) || text.bytes().any(marks::is_mark), ..Profile::default() };
        if !p.calls && !text.contains(" as ") && !text.contains("macro_use") { return p }
        for i in at(text, "macro_rules") {
            let rest = text[i + 11..].trim_start();
            let Some(rest) = rest.strip_prefix('!').map(str::trim_start) else { continue };
            // A comment between them is rare enough.
            if rest.starts_with(['$', '/']) { p.any = true }
            if let Some(name) = rest.split(|c| !word(c)).next().filter(|n| !n.is_empty()) { p.defines.push(name.into()) }
        }
        for i in at(text, "use") {
            let list = text[i..].split(';').next().unwrap_or("");
            for a in at(list, "as") {
                let (from, to) = (words(&list[..a]).last().unwrap_or(""), words(&list[a + 2..]).next().unwrap_or(""));
                if list[..a].contains(['$', '/']) || list[a..].contains(['$', '/']) { p.any = true }
                if to != "_" { p.renames.push((from.into(), to.into())) }
            }
        }
        p
    }
}

/// What is kept from one time to the next.
#[derive(Default)]
pub struct Expanded {
    profiles: HashMap<Box<str>, Profile>,
    /// By module.
    entries: HashMap<Vec<Rc<str>>, Rc<Entry>>,
    ids: HashMap<Rc<str>, u32>,
    last: u32,
    /// What the program was called, which `module_path!()` says in all files.
    root: Box<str>,
    /// The names of macros, and for each file whether one of them stands in it.
    names: Vec<Box<str>>,
    stand: HashMap<Box<str>, bool>,
}
impl Expanded {
    /// Which files have something to do with macros. None if there is none.
    fn which(&mut self, files: &[Given]) -> Option<Vec<bool>> {
        let mut old = std::mem::take(&mut self.profiles);
        let mut changed = old.len() != files.len();
        for f in files {
            let p = match old.remove(f.name) { Some(p) if *p.text == *f.text => p, _ => { changed = true; self.stand.remove(f.name); Profile::of(f.text) } };
            self.profiles.insert(f.name.into(), p);
        }
        if changed {
            let all = || self.profiles.values();
            let mut names: Vec<Box<str>> = all().flat_map(|p| p.defines.iter().cloned()).collect();
            // `#[macro_use]` is for no one else to read.
            if all().any(|p| p.text.contains("macro_use")) { names.push("macro_use".into()) }
            names.sort_unstable();
            names.dedup();
            let mut from = 0;
            while from < names.len() {
                let more: Vec<Box<str>> = all().flat_map(|p| &p.renames).filter(|r| names[from..].contains(&r.0)).map(|r| r.1.clone()).filter(|n| !names.contains(n)).collect();
                from = names.len();
                names.extend(more);
            }
            if !names.is_empty() && all().any(|p| p.any) || names.iter().any(|n| STANDARD.contains(&&**n)) { names = vec!["".into()] }
            if names != self.names { self.stand.clear(); self.names = names }
        }
        let set = crate::Names::new(self.names.iter().map(|n| &**n).filter(|n| !n.is_empty()));
        let all = self.names.iter().any(|n| n.is_empty());
        let mut any = false;
        let which: Vec<bool> = files.iter().map(|f| {
            let is = all || self.profiles[f.name].calls || !self.names.is_empty() && *self.stand.entry(f.name.into()).or_insert_with(|| set.stand_in(f.text));
            any |= is;
            is
        }).collect();
        any.then(|| which.into_iter().zip(files).map(|(w, f)| w || !f.asks.is_empty()).collect())
    }
}

pub(super) struct Files<'a> {
    list: &'a [Given<'a>],
    which: Vec<bool>,
    outside: &'a Outside,
    kept: RefCell<&'a mut Expanded>,
    /// The entry of each, by number, and which file has a module of its own, as far as they were read.
    done: RefCell<Vec<Option<Rc<Entry>>>>,
    known: RefCell<HashMap<Vec<Rc<str>>, usize>>,
    /// The modules in `known`, in the order in which they came.
    order: RefCell<Vec<Vec<Rc<str>>>>,
    /// The first error, and in which file.
    wrong: RefCell<Option<(usize, Diag)>>,
}

impl<'a> Files<'a> {
    /// Expand a file and those that it asks for. After an error, which is in `wrong` then, there is nothing.
    fn file(&'a self, k: usize, way: Way, env: Env) -> Option<Env> {
        let given = &self.list[k];
        self.known.borrow_mut().insert(way.module.clone(), k);
        self.order.borrow_mut().push(way.module.clone());
        if !self.which[k] { return Some(env) }
        let old = self.kept.borrow().entries.get(&way.module).cloned();
        if let Some(e) = old {
            let known = self.order.borrow().len();
            if self.is_same(&e, given, &way, &env)? {
                self.done.borrow_mut()[k] = Some(e.clone());
                return Some(e.out.clone());
            }
            // Whoever reads it again must not know yet what comes later in it.
            for m in self.order.borrow_mut().drain(known..) { self.known.borrow_mut().remove(&m); }
        }
        let fail = |d: Diag| { self.wrong.borrow_mut().get_or_insert((k, d)); };
        let mut lexer = written(given.text);
        if given.text.starts_with('\u{feff}') { lexer.pos = 3 }
        let rest = &given.text[lexer.pos..];
        if rest.starts_with("#!") && !rest[2..].trim_start().starts_with('[') { lexer.pos += rest.find('\n').unwrap_or(rest.len()) }
        let ts = trees(&mut lexer, 0, "", 0, if given.text.contains(CRATE) || given.text.bytes().any(marks::is_mark) { Read::All } else { Read::Calls }).map_err(fail).ok()?;
        let mut e = Expander::new(given.text, given.name, self.outside);
        (e.root, e.folder, e.files, e.cargo) = (self.list[0].name, given.folder.as_deref(), Some((self, k)), given.cargo);
        (e.module, e.testing) = (way.module.clone(), way.testing);
        (e.defs, e.paths, e.modules, e.crates) = (env.defs.to_vec(), env.paths.clone(), env.modules.clone(), env.crates.clone());
        e.scope(&ts, Place::Items, 0, 0, false).map_err(fail).ok()?;
        let mut out = e.known_now();
        if !way.uses { out.defs = env.defs.clone() }
        let (told, taken, unread) = (std::mem::take(&mut e.told), e.taken.take().into_iter().collect(), std::mem::take(&mut e.unread));
        let made = if e.edits.is_empty() { None } else {
            inner::number(given.text, &mut e.edits);
            let (text, map) = e.print().map_err(fail).ok()?;
            Some((text.into(), map.into()))
        };
        let entry = Rc::new(Entry { text: given.text.into(), name: given.name.into(), way: way.clone(), env, out: out.clone(), told, taken, unread, made });
        self.kept.borrow_mut().entries.insert(way.module, entry.clone());
        self.done.borrow_mut()[k] = Some(entry);
        Some(out)
    }
    /// Would this file become the same again? None after an error.
    fn is_same(&'a self, e: &Entry, given: &Given, way: &Way, env: &Env) -> Option<bool> {
        let same = !e.told.outside && *e.text == *given.text && *e.name == *given.name && e.way == *way && e.env.is(env) && e.told.children.len() == given.asks.len()
            && e.told.children.iter().zip(&given.asks).all(|(c, a)| c.0 == a.0);
        if !same { return Some(false) }
        // In the order of the first time: what is asked and which files are read.
        let mut asked = e.told.declared.iter().peekable();
        let mut stays = |n: usize| {
            while let Some(a) = asked.next_if(|a| a.after == n) { if a.name.as_ref().map_or_else(|| self.has_star(&a.module), |name| self.declares(&a.module, name)) != a.is { return false } }
            true
        };
        for (n, ((_, way, before, after), ask)) in e.told.children.iter().zip(&given.asks).enumerate() {
            if !stays(n) || !self.file(ask.1, way.clone(), before.clone())?.is(after) { return Some(false) }
        }
        Some(stays(e.told.children.len()))
    }
    /// Is something declared with this name in the file that has this module, or, if that brings in all of another one, anywhere?
    fn declares(&self, module: &[Rc<str>], name: &str) -> bool {
        let is = |f: &Given| at(f.text, name).any(|i| words(&f.text[..i]).last().is_some_and(|w| matches!(w, "fn" | "struct" | "enum" | "mod" | "trait" | "const" | "static" | "type" | "union" | "mut")));
        let file = self.file_of(module);
        file.is_none_or(is) || file.is_some_and(|f| star(f.text)) && self.list.iter().any(is)
    }
    /// The file of a module, as far as they were read.
    fn file_of(&self, module: &[Rc<str>]) -> Option<&Given<'a>> {
        let known = self.known.borrow();
        (0..=module.len()).rev().find_map(|n| known.get(&module[..n])).map(|&k| &self.list[k])
    }
    /// Does a `use` with `*` stand in the file of this module, or in any one if that may not be read yet?
    fn has_star(&self, module: &[Rc<str>]) -> bool {
        if self.known.borrow().contains_key(module) { return self.file_of(module).is_some_and(|f| star(f.text)) }
        self.list.iter().any(|f| star(f.text))
    }
}

impl<'a> Expander<'a> {
    /// The macros known now, as other files know them.
    fn known_now(&mut self) -> Env {
        let mut defs = self.defs.clone();
        defs.iter_mut().for_each(Def::elsewhere);
        let mut paths = self.paths.clone();
        if paths.values().any(|k| !matches!(k.def.within, 0 | ELSEWHERE)) { Rc::make_mut(&mut paths).values_mut().for_each(|k| k.def.elsewhere()) }
        Env { defs: defs.into(), paths, modules: self.modules.clone(), crates: self.crates.clone() }
    }
    /// `mod name;`, with the `;` at `i`.
    pub(super) fn other_file(&mut self, ts: &[Tree], i: usize, uses: bool) -> Result<(), Diag> {
        let Some((files, me)) = self.files else { return Ok(()) };
        let (at, name) = (ts[i - 1].at, ts[i - 1].text.clone());
        let Some(&(_, k)) = files.list[me].asks.iter().find(|a| a.0 == at) else { return Ok(()) };
        let seen_in = self.seen_in(ts, i);
        self.module.push(name);
        let here = self.here();
        Rc::make_mut(&mut self.modules).insert(here, seen_in);
        let way = Way { module: self.module.clone(), testing: self.testing, uses };
        self.module.pop();
        let before = self.known_now();
        // The error is said by `files`. This one ends all.
        let Some(after) = files.file(k, way.clone(), before.clone()) else { return Err(diag("internal-error", at, at, String::new())) };
        // What this file made is known here as it was.
        let mut paths = after.paths.clone();
        for (path, k) in self.paths.iter().filter(|k| !matches!(k.1.def.within, 0 | ELSEWHERE)) { Rc::make_mut(&mut paths).insert(path.clone(), k.clone()); }
        (self.paths, self.modules) = (paths, after.modules.clone());
        let known = self.defs.len();
        self.defs.extend(after.defs.iter().skip(known).cloned());
        self.told.children.push((at, way, before, after));
        Ok(())
    }
    /// A number for the macro that `ts[range]` defines. In several files it is the same as long as that text is.
    pub(super) fn new_id(&mut self, ts: &[Tree], range: (usize, usize), made: u32) -> u32 {
        let Some((files, _)) = self.files else { return self.count + 1 };
        fn flat(ts: &[Tree], out: &mut String) {
            for t in ts { out.push_str(&format!("{}\u{1}{:?}{}{}{:?}", t.text, t.kind, t.joint, t.wide, t.frag)); if !t.kids.is_empty() { flat(&t.kids, out); out.push('\u{2}') } }
        }
        let ts = &ts[range.0..range.1.min(ts.len())];
        let text: Rc<str> = if made == 0 { self.src[ts[0].at as usize..ts[ts.len() - 1].end as usize].into() } else { let mut s = String::new(); flat(ts, &mut s); s.into() };
        let nth = self.told.own.iter().filter(|o| o.0 == text).count();
        let key: Rc<str> = format!("{}\0{nth}\0{text}", self.here()).into();
        self.told.own.push((text, key.clone()));
        let kept = &mut **files.kept.borrow_mut();
        *kept.ids.entry(key).or_insert_with(|| { kept.last += 1; kept.last })
    }
    /// The rules without contexts, if there are several files.
    pub(super) fn abroad(&self, rules: &Tree) -> Option<Abroad> {
        self.files?;
        fn contexts(ts: &[Tree], all: &mut Vec<u32>) { for t in ts { if !all.contains(&t.context) { all.push(t.context) } contexts(&t.kids, all) } }
        fn plain(ts: &[Tree]) -> Vec<Tree> { ts.iter().map(|t| Tree { context: 0, call: 0, kids: plain(&t.kids).into(), ..t.clone() }).collect() }
        let mut all = vec![];
        contexts(&rules.kids, &mut all);
        Some(if all.len() > 1 { None } else { rules::definition(&plain(&rules.kids)).ok().map(Rc::new) })
    }
    /// Is there also something else with the name of the macro that `path` leads to, in the file that it leads into?
    pub(super) fn is_declared_at(&mut self, path: &[&str], name: &Rc<str>) -> bool {
        let Some((files, _)) = self.files else { return false };
        if path.len() < 2 { return false }
        let module = self.module_of(path);
        let is = files.declares(&module, name);
        self.told.declared.push(Asked { after: self.told.children.len(), module, name: Some(name.clone()), is });
        is
    }
    fn module_of(&self, path: &[&str]) -> Vec<Rc<str>> {
        let whole = self.path(path).unwrap_or_default();
        whole.rsplit_once("::").map_or(vec![], |w| w.0.split("::").map(Rc::from).collect())
    }
    /// Can a `*` bring something, a macro too, where this path leads into?
    pub(super) fn has_star_at(&mut self, path: &[&str]) -> bool {
        let Some((files, _)) = self.files else { return star(self.src) };
        let module = self.module_of(path);
        let is = files.has_star(&module);
        self.told.declared.push(Asked { after: self.told.children.len(), module, name: None, is });
        is
    }
}

/// What a file is after this: its text, if that is another one now, and the way back. Without that it has nothing of macros.
#[derive(Default, Clone)]
pub struct Became { pub text: Option<Rc<str>>, pub map: Option<Arc<Map>> }

/// Those of `crates.others` that the program needs, each after all that it needs itself.
fn in_order(crates: &Crates) -> Vec<usize> {
    fn go(k: usize, crates: &Crates, been: &mut Vec<usize>, out: &mut Vec<usize>) {
        for (_, of) in crates.names.get(k).into_iter().flatten() { let of = *of as usize; if !been.contains(&of) { been.push(of); go(of + 1, crates, been, out); out.push(of) } }
    }
    let mut out = vec![];
    go(0, crates, &mut vec![], &mut out);
    out
}
/// Which crate each file is of, 0 for that of the program.
fn crate_of_each(files: &[Given], crates: &Crates) -> Vec<usize> {
    let mut of = vec![0; files.len()];
    let mut next: Vec<(usize, usize)> = crates.others.iter().enumerate().map(|(k, o)| (o.1 as usize, k + 1)).collect();
    while let Some((f, k)) = next.pop() { of[f] = k; next.extend(files[f].asks.iter().map(|a| (a.1, k))) }
    of
}
/// The files of a program with all calls replaced. `files`: that of the program first. An error comes with the number of its file.
pub fn expand_files(files: &[Given], crates: &Crates, outside: &Outside, kept: &mut Expanded) -> Result<Vec<Became>, (usize, Diag)> {
    let Some(which) = kept.which(files) else {
        kept.entries.clear();
        kept.ids.clear();
        return Ok(vec![Became::default(); files.len()])
    };
    if *kept.root != *files[0].name { kept.entries.clear(); kept.root = files[0].name.into() }
    let all = Files { list: files, which, outside, kept: RefCell::new(kept), done: RefCell::new(vec![None; files.len()]), known: Default::default(), order: Default::default(), wrong: Default::default() };
    // First the crates that others need, so what those export is known.
    let mut env = Env::default();
    if !crates.others.is_empty() {
        let mut own: Vec<Vec<&str>> = vec![vec![]; crates.names.len()];
        for (k, of) in crate_of_each(files, crates).into_iter().enumerate() { own[of].push(files[k].text) }
        env.crates = Names::new(crates, &own).into();
    }
    let way = |module| Way { module, testing: false, uses: false };
    let known = in_order(crates).into_iter().try_for_each(|k| {
        let (path, root) = &crates.others[k];
        let path: Rc<str> = (**path).into();
        // The name of a crate leads to a module, too.
        Rc::make_mut(&mut env.modules).insert(path.to_string(), String::new());
        env = all.file(*root as usize, way(vec![path.clone()]), env.clone())?;
        env.defs = Rc::default();
        for k in Rc::make_mut(&mut env.paths).values_mut().filter(|k| k.def.home.split("::").next() == Some(&*path)) {
            let of = |rules: &Rc<Vec<Rule>>| Rc::new(rules.iter().map(|r| r.of_crate(&path)).collect::<Vec<_>>());
            k.def.rules = of(&k.def.rules);
            if let Some(Some(rules)) = &mut k.def.abroad { *rules = of(rules) }
        }
        Some(())
    }).and_then(|()| all.file(0, way(vec![]), env));
    let (mut kept, done) = (all.kept.borrow_mut(), all.done.take());
    let Some(known) = known else { return Err(all.wrong.take().unwrap_or((0, diag("internal-error", 0, 0, "internal compiler error: a macro failed without an error".into())))) };
    // Whatever nobody asked for is gone.
    kept.entries = done.iter().flatten().map(|e| (e.way.module.clone(), e.clone())).collect();
    let live: std::collections::HashSet<&Rc<str>> = done.iter().flatten().flat_map(|e| e.told.own.iter().map(|o| &o.1)).collect();
    kept.ids.retain(|k, _| live.contains(k));
    let mut e = Expander::new("", files[0].name, outside);
    (e.paths, e.modules, e.crates) = (known.paths, known.modules, known.crates);
    let each = || done.iter().enumerate().filter_map(|(k, e)| Some((k, e.as_ref()?)));
    e.check_all(each().flat_map(|(k, e)| e.unread.iter().map(move |u| (k, u.clone()))).collect(), each().flat_map(|(k, e)| e.taken.iter().map(move |t| (k, t.clone()))).collect())?;
    if each().all(|(_, e)| e.made.is_none()) { return Ok(vec![Became::default(); files.len()]) }
    // The others are read like those then, see `Map::plain`.
    let is_plain = |t: &str| t.is_ascii() && !t.contains('\t');
    Ok(done.iter().zip(files).map(|(e, f)| match e.as_ref().and_then(|e| e.made.clone()) {
        Some((text, map)) => Became { text: Some(text), map: Some(map) },
        None => Became { text: None, map: (!is_plain(f.text)).then(|| Arc::new(Map::plain(f.text))) },
    }).collect())
}

/// The ways back for all of a program. Of each file: where it begins in the text without calls, and in what was written.
pub struct Maps { pub list: Vec<(u32, u32, Option<Arc<Map>>)> }
impl Maps {
    pub fn one(map: Map) -> Maps { Maps { list: vec![(0, 0, Some(Arc::new(map)))] } }
    fn of(&self, at: u32) -> &(u32, u32, Option<Arc<Map>>) { &self.list[self.list.partition_point(|f| f.0 <= at).saturating_sub(1)] }
    fn stand(&self, i: &crate::Item) -> (u32, Option<&Map>, Stand) {
        let (from, _, map) = self.of(i.start);
        (*from, map.as_deref(), Stand { line: i.line, start: i.start - from, end: i.end - from, col: i.col })
    }
    /// Make errors ones about what was written.
    pub fn report(&self, ds: &mut [Diag]) {
        for d in ds {
            let (from, to, map) = self.of(d.start);
            let moved = |at: &mut u32, (from, to): (u32, u32)| *at = at.saturating_sub(from) + to;
            if let Some(f) = &mut d.fix {
                let (from, to, other) = self.of(f.start);
                if other.is_some() { d.fix = None } else { moved(&mut f.start, (*from, *to)); moved(&mut f.end, (*from, *to)) }
            }
            (d.start, d.end) = (d.start - from, d.end.saturating_sub(*from));
            let fix = d.fix.take();
            if let Some(map) = map { map.report(std::slice::from_mut(d)) }
            (d.start, d.end) = (d.start + to, d.end + to);
            d.fix = fix;
        }
    }
    /// Replace the places in the code of an item by those in its file.
    pub fn positions(&self, src: &str, item: &crate::Item, ir: &mut pon_ir::IrFn) {
        if let (from, Some(map), item) = self.stand(item) { map.positions(&src[from as usize..], item, ir) }
    }
    /// The same for the code of a `#[derive(..)]`, see `Map::derived_positions`.
    pub fn derived_positions(&self, src: &str, item: &crate::Item, above: u32, ir: &mut pon_ir::IrFn) {
        if let (from, Some(map), item) = self.stand(item) { map.derived_positions(&src[from as usize..], item, above, ir) }
    }
    /// Did places in an item with the same text move between two versions of the program, either of which may have no macros?
    pub fn moved(new: Option<&Maps>, item: &crate::Item, old: Option<&Maps>, before: &crate::Item) -> bool {
        if new.is_none() && old.is_none() { return false }
        fn of<'m>(m: Option<&'m Maps>, i: &crate::Item) -> (Option<&'m Map>, Stand) {
            m.map_or((None, Stand { line: i.line, start: i.start, end: i.end, col: i.col }), |m| { let s = m.stand(i); (s.1, s.2) })
        }
        let ((a, item), (b, before)) = (of(new, item), of(old, before));
        Map::moved(a, item, b, before)
    }
    /// The same for a whole program.
    pub fn differs(new: Option<&Maps>, old: Option<&Maps>) -> bool {
        let none = |m: &Maps| m.list.iter().all(|f| f.2.is_none());
        match (new, old) {
            (Some(a), Some(b)) => a.list.len() != b.list.len() || a.list.iter().zip(&b.list).any(|(a, b)| (a.0, a.1) != (b.0, b.1) || !a.2.as_ref().zip(b.2.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b)) && Map::differs(a.2.as_deref(), b.2.as_deref())),
            (Some(m), None) | (None, Some(m)) => !none(m),
            (None, None) => false,
        }
    }
}
