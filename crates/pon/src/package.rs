//! From the folder of a package to its programs: which files, which crates they need, and what each calls the others.
//!
//! The command does this anew each time and sends the background process what came out. These few files are read in no time, and
//! so nobody has to notice that one of them has changed.
use crate::files::{About, Crate, Crates};
use crate::manifest::{self, Dependency, Fault, Package, Version, Workspace};
use crate::toml::{self, At};
use pon_front::files::CRATE;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// What is wrong, and where: the file as it is shown, and its text if the place says something.
#[derive(Debug)]
pub struct Trouble { pub code: &'static str, pub message: String, pub file: String, pub text: String, pub at: Option<At> }
type Res<T> = Result<T, Box<Trouble>>;

/// A program or a library that is compiled: its first file from the current folder on, the crates that it needs, and the folder of
/// its package. `name`: as the package calls it.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal { pub name: String, pub is_lib: bool, pub file: PathBuf, pub crates: Crates, pub package: String, pub folder: PathBuf, /** The folder of its workspace, for what `build` writes. */ pub top: PathBuf,
    /// The programs of its package that must be built before, since the files of its tests name them with `CARGO_BIN_EXE_`.
    pub bins: Vec<Goal>,
    /// Is it only looked at, whatever the command does with the others?
    pub only_check: bool }
/// Which package and which of its programs are meant.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Choice { pub package: Option<String>, pub bin: Option<String> }

/// `folder`: from the current one on. `real`: what tells it from others.
struct Loaded { folder: PathBuf, real: PathBuf, text: String, package: Package, space: Option<usize> }
impl Loaded {
    fn wrong(&self, code: &'static str, at: At, message: String) -> Box<Trouble> { Box::new(Trouble { code, message, file: shown(&self.folder.join("Cargo.toml")), text: self.text.clone(), at: Some(at) }) }
}
struct Space { folder: PathBuf, real: PathBuf, text: String, is: Workspace }
/// All that was read so far. `of`: for each package that is needed, its features and those of its dependencies that may be left out
/// but are not. `known`: the package in each folder. `lenient`: is what Pon does not support passed over, since maybe nobody needs it?
#[derive(Default)]
struct All { packages: Vec<Loaded>, spaces: Vec<Space>, of: BTreeMap<usize, Wants>, known: BTreeMap<PathBuf, usize>, lenient: bool }
#[derive(Default, Clone, PartialEq)]
struct Wants { features: BTreeSet<String>, optional: BTreeSet<String> }

struct Disk<'a>(&'a Path);
impl manifest::Files for Disk<'_> {
    fn is_file(&self, path: &str) -> bool { self.0.join(path).is_file() }
    fn list(&self, path: &str) -> Vec<(String, bool)> {
        let mut all: Vec<_> = std::fs::read_dir(self.0.join(path)).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir())).collect();
        all.sort();
        all
    }
}

/// A path without `.`, and without `..` after a name. An empty one is the current folder.
fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => { out.pop(); }
            c => out.push(c),
        }
    }
    out
}
fn here(path: &Path) -> &Path { if path.as_os_str().is_empty() { Path::new(".") } else { path } }
/// As cargo and rustc show it, also on Windows.
pub fn shown(path: &Path) -> String { let s = path.to_string_lossy(); if cfg!(windows) { s.replace('\\', "/") } else { s.into_owned() } }
/// The folder around one, from the current one on. None at the root of the disk.
fn above(folder: &Path, real: &Path) -> Option<(PathBuf, PathBuf)> { Some((clean(&folder.join("..")), real.parent()?.to_path_buf())) }

/// Does a name fit `*` and `?`?
fn fits(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some(b'*'), _) => fits(&pattern[1..], name) || !name.is_empty() && fits(pattern, &name[1..]),
        (Some(b'?'), Some(_)) => fits(&pattern[1..], &name[1..]),
        (Some(a), Some(b)) if a == b => fits(&pattern[1..], &name[1..]),
        _ => false,
    }
}
/// The folders that a member of a workspace names.
fn folders(from: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut all = vec![from.to_path_buf()];
    for part in pattern.split('/').filter(|p| !p.is_empty()) {
        if !part.contains(['*', '?']) { for f in &mut all { *f = clean(&f.join(part)) } continue }
        all = all.iter().flat_map(|f| {
            let names = manifest::Files::list(&Disk(here(f)), "");
            names.into_iter().filter(|(n, is)| *is && fits(part.as_bytes(), n.as_bytes())).map(|n| f.join(n.0)).collect::<Vec<_>>()
        }).collect();
    }
    all
}

fn say<T>(code: &'static str, file: &Path, message: String) -> Res<T> { Err(Box::new(Trouble { code, message, file: shown(file), text: String::new(), at: None })) }
/// The text of a manifest and what is in it.
fn read(folder: &Path) -> Res<(String, toml::Table)> {
    let file = folder.join("Cargo.toml");
    let text = match std::fs::read(&file).map(String::from_utf8) {
        Ok(Ok(text)) => text,
        Ok(Err(e)) => return say("invalid-utf8", &file, format!("the file is not valid UTF-8 at byte {}", e.utf8_error().valid_up_to())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return say("file-not-found", &file, format!("there is no file `{}`", shown(&file))),
        Err(e) => return say("cannot-read", &file, format!("cannot read {}: {e}", shown(&file))),
    };
    match toml::read(&text) {
        Ok(t) => Ok((text, t)),
        Err(w) => Err(Box::new(Trouble { code: "syntax", message: w.message, file: shown(&file), text, at: Some(w.at) })),
    }
}
fn told(folder: &Path, text: &str, f: Fault) -> Box<Trouble> { Box::new(Trouble { code: f.code, message: f.message, file: shown(&folder.join("Cargo.toml")), text: text.into(), at: Some(f.at) }) }
fn real(folder: &Path) -> Res<PathBuf> { std::fs::canonicalize(here(folder)).or_else(|e| say("file-not-found", folder, format!("there is no folder `{}`: {e}", shown(here(folder))))) }

impl All {
    /// The workspace in this folder, if there is one.
    fn space(&mut self, folder: &Path, at: &Path) -> Res<Option<usize>> {
        if let Some(i) = self.spaces.iter().position(|s| s.real == at) { return Ok(Some(i)) }
        if !folder.join("Cargo.toml").is_file() { return Ok(None) }
        let (text, table) = read(folder)?;
        let Some(is) = manifest::workspace(&table).map_err(|f| told(folder, &text, f))? else { return Ok(None) };
        self.spaces.push(Space { folder: folder.into(), real: at.into(), text, is });
        Ok(Some(self.spaces.len() - 1))
    }
    /// The one that a package belongs to: what it says, or the next one around it that does not exclude it.
    fn space_of(&mut self, folder: &Path, at: &Path, table: &toml::Table) -> Res<Option<usize>> {
        if table.get("workspace").is_some() { return self.space(folder, at) }
        if let Some(toml::Item { value: toml::Value::Table(p), .. }) = table.get("package") && let Some(toml::Item { value: toml::Value::Text(w), .. }) = p.get("workspace") {
            let of = clean(&folder.join(w));
            let at = real(&of)?;
            return match self.space(&of, &at)? { Some(s) => Ok(Some(s)), None => say("wrong-manifest", &folder.join("Cargo.toml"), format!("`{}` is no workspace", shown(&of.join("Cargo.toml")))) };
        }
        let mut next = above(folder, at);
        while let Some((f, r)) = next {
            if let Some(s) = self.space(&f, &r)? {
                let rest = at.strip_prefix(&r).unwrap_or(at);
                let excluded = self.spaces[s].is.exclude.iter().any(|e| rest.starts_with(clean(Path::new(e))));
                let named = self.spaces[s].is.members.iter().any(|m| folders(&self.spaces[s].folder, &m.0).iter().any(|f| f == folder));
                return Ok((!excluded || named).then_some(s));
            }
            next = above(&f, &r);
        }
        Ok(None)
    }
    /// The package in this folder. None if there is only a workspace.
    fn package(&mut self, folder: &Path) -> Res<Option<usize>> {
        if let Some(i) = self.known.get(folder) { return Ok(Some(*i)) }
        let at = real(folder)?;
        if let Some(i) = self.packages.iter().position(|p| p.real == at) { self.known.insert(folder.into(), i); return Ok(Some(i)) }
        let (text, table) = read(folder)?;
        let space = self.space_of(folder, &at, &table)?;
        let ws = space.map(|s| &self.spaces[s].is);
        let Some(package) = manifest::package(&table, ws, &Disk(here(folder))).map_err(|f| told(folder, &text, f))? else { return Ok(None) };
        let p = Loaded { folder: folder.into(), real: at, text, package, space };
        for d in &p.package.dev_dependencies {
            // cargo compares the paths, not where links lead.
            if let Some(o) = p.package.dependencies.iter().find(|o| o.key == d.key) && self.source(&p, o) != self.source(&p, d) { return Err(p.wrong("wrong-manifest", d.at, format!("the dependency `{}` is another package for the tests than for all else; give one of them another name, with `package = \"{}\"`", d.key, d.package))) }
        }
        self.known.insert(folder.into(), self.packages.len());
        self.packages.push(p);
        Ok(Some(self.packages.len() - 1))
    }
    /// The folder of a dependency, if it says one.
    fn source(&self, p: &Loaded, d: &Dependency) -> Option<PathBuf> {
        let from = if d.from_workspace { p.space.map_or(&p.folder, |s| &self.spaces[s].folder) } else { &p.folder };
        Some(whole(&from.join(d.path.as_ref()?)))
    }
    /// The package that a dependency means.
    fn needed(&mut self, by: usize, d: &Dependency) -> Res<usize> {
        let p = &self.packages[by];
        let Some(path) = &d.path else {
            return Err(p.wrong("unsupported", d.at, format!("packages from a registry are not supported yet: get the files of `{}` and name their folder with `path`", d.package)));
        };
        let from = if d.from_workspace { p.space.map_or(&p.folder, |s| &self.spaces[s].folder) } else { &p.folder };
        let folder = clean(&from.join(path));
        if !self.known.contains_key(&folder) && !folder.join("Cargo.toml").is_file() { return Err(p.wrong("wrong-manifest", d.at, format!("there is no package in `{}`", shown(here(&folder))))) }
        let found = self.package(&folder)?;
        let p = &self.packages[by];
        let Some(k) = found else { return Err(p.wrong("wrong-manifest", d.at, format!("`{}` is only a workspace, not a package", shown(here(&folder))))) };
        let of = &self.packages[k].package;
        if of.name != d.package { return Err(p.wrong("wrong-manifest", d.at, format!("the package in `{}` is called `{}`, not `{}`", shown(here(&folder)), of.name, d.package))) }
        if let Some(v) = &d.version && !v.takes(&of.version) { return Err(p.wrong("wrong-manifest", d.at, format!("`{}` in `{}` has the version {}, which `{}` does not take", of.name, shown(here(&folder)), of.version, v.text))) }
        if of.lib.is_none() { return Err(p.wrong("unsupported", d.at, format!("the package `{}` has no library, so nothing in it can be used here", of.name))) }
        Ok(k)
    }
    /// What these packages need in this folder, too.
    fn near(&mut self, out: &mut Vec<usize>, at: &Path, space: Option<usize>) -> Res<()> {
        let mut i = 0;
        while i < out.len() {
            let p = &self.packages[out[i]].package;
            for d in p.dependencies.iter().chain(&p.dev_dependencies).filter(|d| d.path.is_some()).cloned().collect::<Vec<_>>() {
                let k = match self.needed(out[i], &d) { Err(e) if e.code == "unsupported" => continue, k => k? };
                if self.packages[k].real.starts_with(at) && self.packages[k].space == space && !out.contains(&k) { out.push(k) }
            }
            i += 1;
        }
        for (i, &k) in out.iter().enumerate() {
            let p = &self.packages[k];
            if let Some(o) = out[..i].iter().map(|&o| &self.packages[o]).find(|o| o.package.name == p.package.name) { return say("wrong-manifest", &p.folder.join("Cargo.toml"), format!("`{}` has the name `{}` too, and stands in the same workspace", shown(&o.folder.join("Cargo.toml")), p.package.name)) }
        }
        Ok(())
    }
    /// The packages of a workspace that nobody has written down: a package, and what it needs inside of its folder.
    fn near_alone(&mut self, k: usize) -> Res<Vec<usize>> { let mut out = vec![k]; self.near(&mut out, &self.packages[k].real.clone(), None)?; Ok(out) }
    /// All packages of a workspace: those that it names, its own, and what these need inside of its folder.
    fn members_of(&mut self, s: usize) -> Res<Vec<usize>> {
        let (folder, at, named) = (self.spaces[s].folder.clone(), self.spaces[s].real.clone(), self.spaces[s].is.members.clone());
        let mut out: Vec<usize> = self.package(&folder)?.into_iter().collect();
        for (m, place) in named {
            let wrong = |all: &All, code, message| Box::new(Trouble { code, message, file: shown(&folder.join("Cargo.toml")), text: all.spaces[s].text.clone(), at: Some(place) });
            if m.contains(['[', '{']) || m.contains("**") { return Err(wrong(self, "unsupported", "only `*` and `?` are supported in the names of members".into())) }
            let all = folders(&folder, &m);
            if all.is_empty() { return Err(wrong(self, "wrong-manifest", format!("there is no folder `{m}`"))) }
            for f in all {
                let excluded = self.spaces[s].is.exclude.iter().any(|e| f == clean(&folder.join(e)));
                if excluded && m.contains(['*', '?']) { continue }
                if !f.join("Cargo.toml").is_file() { return Err(wrong(self, "wrong-manifest", format!("there is no package in `{}`", shown(here(&f))))) }
                if let Some(k) = self.package(&f)? && !out.contains(&k) { out.push(k) }
            }
        }
        self.near(&mut out, &at, Some(s))?;
        Ok(out)
    }
    /// Is each of its `default-members` one of these, or left out by `exclude`?
    fn usual_members(&self, s: usize, members: &[usize]) -> Res<()> {
        let Space { folder, text, is, .. } = &self.spaces[s];
        for (m, place) in is.default_members.iter().flatten() {
            let wrong = |message| Err(Box::new(Trouble { code: "wrong-manifest", message, file: shown(&folder.join("Cargo.toml")), text: text.clone(), at: Some(*place) }));
            let all = folders(folder, m);
            if all.is_empty() { return wrong(format!("there is no folder `{m}`, so it is no member of this workspace")) }
            for f in all {
                let left_out = || is.exclude.iter().any(|e| f == clean(&folder.join(e))) && is.members.iter().any(|m| folders(folder, &m.0).contains(&f));
                if !self.known.get(&f).is_some_and(|k| members.contains(k)) && !left_out() { return wrong(format!("`{}` is no member of this workspace", shown(here(&f)))) }
            }
        }
        Ok(())
    }
    /// Does every feature and dependency of these packages mean something, wanted or not, also in what they need? cargo asks this of
    /// all packages of a workspace, with all their features.
    fn verify(&mut self, members: &[usize]) -> Res<()> {
        self.lenient = true;
        for &k in members {
            let p = &self.packages[k].package;
            let all = Wants { features: p.features.iter().map(|f| f.0.clone()).collect(), optional: p.dependencies.iter().filter(|d| d.optional).map(|d| d.name.clone()).collect() };
            self.of.insert(k, all);
        }
        self.resolve(members, true)?;
        for &k in members { self.collect(k, true, &mut vec![], &mut vec![])? }
        self.of.clear();
        self.lenient = false;
        Ok(())
    }
    /// Like `needed`. None if this cannot be used here, and nobody has asked for it yet.
    fn maybe(&mut self, by: usize, d: &Dependency) -> Res<Option<usize>> { match self.needed(by, d) { Err(e) if self.lenient && e.code == "unsupported" => Ok(None), k => k.map(Some) } }

    /// Its features that are wanted if nobody says otherwise.
    fn usual(&mut self, k: usize, at: At, by: usize) -> Res<()> { if self.packages[k].package.features.iter().any(|f| f.0 == "default") { self.enable(k, "default", at, by) } else { Ok(()) } }
    /// `feature` of the package `k` is wanted, or one of a dependency, as it is written in a list of features.
    fn enable(&mut self, k: usize, feature: &str, at: At, by: usize) -> Res<()> {
        let p = &self.packages[k].package;
        let optional = |n: &str| p.dependencies.iter().any(|d| d.optional && d.name == n.replace('-', "_"));
        let named = |n: &str| p.features.iter().any(|f| f.1.iter().any(|v| v.strip_prefix("dep:") == Some(n)));
        if let Some(d) = feature.strip_prefix("dep:") {
            if !optional(d) { return Err(self.packages[k].wrong("wrong-manifest", (0, 0), format!("the feature `{feature}` names no dependency that is `optional`"))) }
            self.of.entry(k).or_default().optional.insert(d.replace('-', "_"));
            return Ok(());
        }
        if let Some((d, f)) = feature.split_once('/') {
            let (d, weak) = d.strip_suffix('?').map_or((d, false), |d| (d, true));
            let name = d.replace('-', "_");
            let Some(of) = p.dependencies.iter().chain(&p.dev_dependencies).find(|o| o.name == name).cloned() else { return Err(self.packages[k].wrong("wrong-manifest", (0, 0), format!("the feature `{feature}` names no dependency"))) };
            if of.optional && !weak { let is = p.features.iter().any(|f| f.0 == d) || !named(d); let w = self.of.entry(k).or_default(); w.optional.insert(name.clone()); if is { w.features.insert(d.into()); } }
            if !of.optional || self.of.get(&k).is_some_and(|w| w.optional.contains(&name)) { return match self.maybe(k, &of)? { Some(to) => self.enable(to, f, of.at, k), None => Ok(()) } }
            return Ok(());
        }
        if p.features.iter().any(|f| f.0 == feature) { self.of.entry(k).or_default().features.insert(feature.into()); return Ok(()) }
        // Without a `dep:` for it, a dependency that may be left out is a feature too.
        if optional(feature) && !named(feature) { let w = self.of.entry(k).or_default(); w.features.insert(feature.into()); w.optional.insert(feature.replace('-', "_")); return Ok(()) }
        let m = format!("the package `{}` has no feature `{feature}`", p.name);
        Err(self.packages[by].wrong("wrong-manifest", at, m))
    }
    /// All that `goals` need, with the features that anybody wants, which all have then. `tests`: also what only the tests of these need.
    fn resolve(&mut self, goals: &[usize], tests: bool) -> Res<()> {
        for &k in goals { self.of.entry(k).or_default(); self.usual(k, (0, 0), k)? }
        loop {
            let before = self.of.clone();
            for (k, w) in &before {
                let p = &self.packages[*k].package;
                let more: Vec<String> = p.features.iter().filter(|f| w.features.contains(&f.0)).flat_map(|f| f.1.clone()).collect();
                let needs: Vec<Dependency> = p.dependencies.iter().filter(|d| !d.optional || w.optional.contains(&d.name)).chain(p.dev_dependencies.iter().filter(|_| tests && goals.contains(k))).cloned().collect();
                for f in more { self.enable(*k, &f, (0, 0), *k)? }
                for d in needs {
                    let Some(to) = self.maybe(*k, &d)? else { continue };
                    self.of.entry(to).or_default();
                    if d.default_features { self.usual(to, d.at, *k)? }
                    for f in &d.features { self.enable(to, f, d.at, *k)? }
                }
            }
            if before == self.of { return Ok(()) }
        }
    }
    /// The dependencies of a package that count, and which package each is.
    fn needs(&mut self, k: usize, tests: bool) -> Res<Vec<(Dependency, usize)>> {
        let w = self.of.get(&k).cloned().unwrap_or_default();
        let p = &self.packages[k].package;
        let all: Vec<Dependency> = p.dependencies.iter().filter(|d| !d.optional || w.optional.contains(&d.name)).chain(p.dev_dependencies.iter().filter(|_| tests)).cloned().collect();
        let mut out: Vec<(Dependency, usize)> = vec![];
        for d in all { let Some(to) = self.maybe(k, &d)? else { continue }; if !out.iter().any(|o| o.0.name == d.name) { out.push((d, to)) } }
        Ok(out)
    }
    /// Every crate behind this package, each once, those first that are asked for first. `way`: from the program to here.
    fn collect(&mut self, k: usize, tests: bool, way: &mut Vec<usize>, out: &mut Vec<usize>) -> Res<()> {
        // What is there for tests may need this package again: that is its library then, as others know it.
        if !tests { way.push(k) }
        for (d, to) in self.needs(k, tests)? {
            if way.contains(&to) {
                let names: Vec<&str> = way.iter().skip_while(|w| **w != to).chain([&to]).map(|w| &*self.packages[*w].package.name).collect();
                let m = format!("these packages need each other in a circle: {}", names.join(" -> "));
                return Err(self.packages[k].wrong("wrong-manifest", d.at, m));
            }
            if !out.contains(&to) { out.push(to); self.collect(to, false, way, out)? }
        }
        if !tests { way.pop(); }
        Ok(())
    }
    /// What the first file of a program in `k` needs. `own`: can it use the library of its package?
    fn crates(&mut self, k: usize, own: bool, tests: bool, base: &Path, top: &Path) -> Res<Crates> {
        let mut list = vec![];
        if own { list.push(k) }
        self.collect(k, tests, &mut vec![], &mut list)?;
        // The names of the crates as programs know them, without those that no dependency is called.
        let lib = |all: &All, k: usize| all.packages[k].package.lib.clone().expect("it was asked for");
        let paths: Vec<Box<str>> = list.iter().enumerate().map(|(i, &k)| {
            let name = lib(self, k).name;
            let before = list[..i].iter().filter(|&&o| lib(self, o).name == name).count();
            format!("{name}{CRATE}{}", if before == 0 { String::new() } else { (before + 1).to_string() }).into()
        }).collect();
        let named = |all: &mut All, of: usize, tests: bool| -> Res<Vec<(Box<str>, u16)>> {
            let mut out = vec![];
            for (d, to) in all.needs(of, tests)? {
                // One that got no name of its own is called as its library is.
                let name = if d.name == d.package.replace('-', "_") { lib(all, to).name } else { d.name.clone() };
                if matches!(&*name, "std" | "core" | "alloc" | "test" | "proc_macro") { return Err(all.packages[of].wrong("unsupported", d.at, format!("a dependency called `{name}` would hide a crate of Rust"))) }
                if out.iter().any(|(n, _): &(Box<str>, u16)| **n == *name) { return Err(all.packages[of].wrong("wrong-manifest", d.at, format!("two dependencies are called `{name}` in the program"))) }
                let to = list.iter().position(|&l| l == to).expect("it was collected") as u16;
                if let Some((n, _)) = out.iter().find(|o| o.1 == to) { return Err(all.packages[of].wrong("wrong-manifest", d.at, format!("this package is a dependency already, called `{n}`"))) }
                out.push((name.into(), to));
            }
            Ok(out)
        };
        let mut names = named(self, k, tests)?;
        if own {
            let l = lib(self, k);
            if names.iter().any(|n| *n.0 == *l.name) { return Err(self.packages[k].wrong("unsupported", l.at, format!("the library of this package and a dependency are both called `{}`", l.name))) }
            names.push((l.name.into(), 0));
        }
        let mut others = vec![];
        for (&of, path) in list.iter().zip(paths) {
            let file = self.packages[of].folder.join(lib(self, of).path);
            let is = About { shown: called(&file, top), ..self.about(of, &lib(self, of).name, None) };
            others.push(Crate { path, file: from(base, &clean(&file)), names: named(self, of, false)?, is });
        }
        Ok(Crates { names, others, is: About::default() })
    }
    /// What the code in this package may ask about it. `name`: of the crate. `bin`: of the program, if it is one.
    fn about(&self, k: usize, name: &str, bin: Option<&str>) -> About {
        let p = &self.packages[k];
        let folder = std::env::current_dir().map_or(p.real.clone(), |d| clean(&d.join(&p.folder)));
        let Version { main: (a, b, c), pre, .. } = &p.package.version;
        let mut all: Vec<(&str, String)> = vec![("CARGO_PKG_NAME", p.package.name.clone()), ("CARGO_PKG_VERSION", p.package.version.to_string()), ("CARGO_PKG_VERSION_MAJOR", a.to_string()), ("CARGO_PKG_VERSION_MINOR", b.to_string()), ("CARGO_PKG_VERSION_PATCH", c.to_string()), ("CARGO_PKG_VERSION_PRE", pre.clone()),
            ("CARGO_CRATE_NAME", name.replace('-', "_")), ("CARGO_MANIFEST_DIR", folder.to_string_lossy().into_owned()), ("CARGO_MANIFEST_PATH", folder.join("Cargo.toml").to_string_lossy().into_owned())];
        all.extend(bin.map(|b| ("CARGO_BIN_NAME", b.to_string())));
        all.extend(p.package.about.iter().cloned());
        About { bare: true, examples: false, main: false, shown: "".into(), features: self.of.get(&k).map(|w| w.features.iter().map(|f| (**f).into()).collect()).unwrap_or_default(), variables: all.into_iter().map(|(n, v)| (n.into(), v.into())).collect() }
    }
    fn goal(&mut self, k: usize, t: &manifest::Target, is_lib: bool, tests: bool) -> Res<Goal> {
        let p = &self.packages[k];
        let (folder, file) = (p.folder.clone(), clean(&p.folder.join(&t.path)));
        let has = self.of.get(&k).map(|w| w.features.clone()).unwrap_or_default();
        if let Some(n) = t.needs.iter().find(|n| !has.contains(*n)) { return Err(p.wrong("wrong-manifest", t.at, format!("`{}` needs the feature `{n}`, which is not wanted", t.name))) }
        let own = !is_lib && p.package.lib.is_some();
        let top = p.space.map_or(&p.folder, |s| &self.spaces[s].folder).clone();
        let mut crates = self.crates(k, own, tests, file.parent().unwrap_or(Path::new("")), &top)?;
        crates.is = self.about(k, &t.name, self.packages[k].package.bins.contains(t).then_some(&t.name));
        (crates.is.bare, crates.is.main, crates.is.shown) = (!tests, !tests && !is_lib, called(&file, &top));
        Ok(Goal { name: t.name.clone(), is_lib, file, crates, package: self.packages[k].package.name.clone(), folder, top, bins: vec![], only_check: false })
    }
}
impl Goal {
    /// The same for somebody in the folder of the package: its first file, and the crates that it needs.
    pub fn moved(&self) -> (PathBuf, Crates) {
        let file = from(&self.folder, &self.file);
        let base = |f: &Path| f.parent().unwrap_or(Path::new("")).to_path_buf();
        let (old, new) = (base(&self.file), base(&file));
        let mut crates = self.crates.clone();
        for c in &mut crates.others { c.file = from(&new, &from(&self.folder, &clean(&old.join(&c.file)))) }
        (file, crates)
    }
}
/// The name that `file!` has for a file: from the folder of the workspace on, and all of it if it is not in there.
fn called(file: &Path, top: &Path) -> Box<str> {
    let (file, top) = (whole(file), whole(top));
    file.strip_prefix(top).unwrap_or(&file).to_string_lossy().into()
}
fn whole(p: &Path) -> PathBuf { std::env::current_dir().map_or(clean(p), |d| clean(&d.join(p))) }
/// The path of `to` for somebody in the folder `base`. Both are clean and from the current folder on.
fn from(base: &Path, to: &Path) -> PathBuf {
    if to.is_absolute() || base.is_absolute() { return to.into() }
    let (a, b): (Vec<Component>, Vec<Component>) = (base.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    // Nobody can say what the folder is called that `..` leaves.
    if a[same..].contains(&Component::ParentDir) { return std::env::current_dir().map_or(to.into(), |d| d.join(to)) }
    let mut out = PathBuf::new();
    for _ in same..a.len() { out.push("..") }
    out.extend(&b[same..]);
    out
}

/// The package around the current folder, or those that `choice` names.
fn chosen(all: &mut All, choice: &Choice) -> Res<Vec<usize>> {
    let (mut folder, mut at) = (PathBuf::new(), real(Path::new(""))?);
    while !folder.join("Cargo.toml").is_file() {
        let Some(next) = above(&folder, &at) else { return say("no-package", Path::new("Cargo.toml"), "there is no `Cargo.toml` here or in a folder around this; name the FILE of a program".into()) };
        (folder, at) = next;
    }
    let own = all.package(&folder)?;
    let space = match own { Some(k) => all.packages[k].space, None => all.space(&folder, &at)? };
    let members = match (space, own) { (Some(s), _) => all.members_of(s)?, (None, Some(k)) => all.near_alone(k)?, _ => vec![] };
    if members.is_empty() { return say("wrong-manifest", &folder.join("Cargo.toml"), "this workspace has no members, and there is no `[package]` here".into()) }
    all.verify(&members)?;
    if let (Some(k), Some(s)) = (own, space) && !members.contains(&k) {
        return say("wrong-manifest", &folder.join("Cargo.toml"), format!("this package stands in the workspace of `{}` but is no member of it; add it to `members` or to `exclude` there, or give this one an empty `[workspace]`", shown(&all.spaces[s].folder.join("Cargo.toml"))));
    }
    // cargo looks at this only in the folder of the workspace.
    if let Some(s) = space && all.spaces[s].folder == folder { all.usual_members(s, &members)? }
    if let Some(name) = &choice.package {
        return match members.iter().find(|&&k| all.packages[k].package.name == *name) {
            Some(&k) => Ok(vec![k]),
            None => say("no-package", &folder.join("Cargo.toml"), format!("there is no package `{name}` here; there is {}", members.iter().map(|&k| format!("`{}`", all.packages[k].package.name)).collect::<Vec<_>>().join(", "))),
        };
    }
    if let Some(k) = own && all.packages[k].space.is_none_or(|s| all.spaces[s].is.default_members.is_none() || all.spaces[s].folder != folder) { return Ok(vec![k]) }
    let Some(s) = space else { return Ok(members) };
    let Some(usual) = all.spaces[s].is.default_members.clone() else { return Ok(members) };
    let mut out = vec![];
    for (m, _) in usual { for f in folders(&all.spaces[s].folder.clone(), &m) { if let Some(k) = all.known.get(&f).filter(|k| members.contains(k)) && !out.contains(k) { out.push(*k) } } }
    if out.is_empty() { return say("wrong-manifest", &folder.join("Cargo.toml"), "`default-members` names no package, so there is nothing to do; name one with `-p`".into()) }
    Ok(out)
}
/// The programs of these packages that `choice` means, those that lack a feature too if it names them.
fn bins(all: &All, of: &[usize], choice: &Choice) -> Res<Vec<(usize, manifest::Target)>> {
    let mut bins: Vec<(usize, manifest::Target)> = of.iter().flat_map(|&k| all.packages[k].package.bins.iter().map(move |b| (k, b.clone()))).collect();
    if let Some(name) = &choice.bin {
        bins.retain(|b| b.1.name == *name);
        if bins.is_empty() { return say("no-program", &all.packages[of[0]].folder.join("Cargo.toml"), format!("there is no program `{name}` here")) }
    }
    Ok(bins)
}
/// Does it have all features that this needs?
fn has(all: &All, k: usize, t: &manifest::Target) -> bool { t.needs.iter().all(|n| all.of.get(&k).is_some_and(|w| w.features.contains(n))) }
/// What `run` starts: one program.
pub fn program(choice: &Choice) -> Res<Goal> {
    let mut all = All::default();
    let of = chosen(&mut all, choice)?;
    all.resolve(&of, false)?;
    let mut bins = bins(&all, &of, choice)?;
    if bins.len() > 1 && choice.bin.is_none() {
        let usual: Vec<_> = bins.iter().filter(|b| all.packages[b.0].package.default_run.as_ref() == Some(&b.1.name)).cloned().collect();
        if usual.len() == 1 { bins = usual }
    }
    let file = all.packages[of[0]].folder.join("Cargo.toml");
    match &bins[..] {
        [(k, t)] => all.goal(*k, t, false, false),
        [] => say("no-program", &file, "there is only a library here, and no program to run".into()),
        more => say("no-program", &file, format!("there are several programs here; choose one with `{}`: {}", if choice.bin.is_some() { "-p" } else { "--bin" }, more.iter().map(|b| format!("`{}`", if choice.bin.is_some() { &all.packages[b.0].package.name } else { &b.1.name })).collect::<Vec<_>>().join(", "))),
    }
}
/// What `build` makes: all programs. A library that is in none of them is looked at all the same. `one`: is there a name for the output?
pub fn builds(choice: &Choice, one: bool) -> Res<Vec<Goal>> {
    let mut all = All::default();
    let of = chosen(&mut all, choice)?;
    all.resolve(&of, false)?;
    let mut out: Vec<Goal> = vec![];
    for (k, t) in bins(&all, &of, choice)? {
        if choice.bin.is_none() && !has(&all, k, &t) { continue }
        let g = all.goal(k, &t, false, false)?;
        // cargo warns that both are written to the same place.
        if let Some(o) = out.iter().find(|o| o.name == g.name) { return say("unsupported", &g.folder.join("Cargo.toml"), format!("the packages `{}` and `{}` both have a program `{}`, which would be the same file; choose one with `-p`", o.package, g.package, g.name)) }
        out.push(g);
    }
    if one && out.len() != 1 { return say("no-program", &all.packages[of[0]].folder.join("Cargo.toml"), if out.is_empty() { "there is no program here for `-o`".into() } else { format!("there are several programs here; choose one for `-o` with `--bin`: {}", out.iter().map(|g| format!("`{}`", g.name)).collect::<Vec<_>>().join(", ")) }) }
    for k in of {
        let p = &all.packages[k].package;
        if choice.bin.is_none() && let Some(l) = p.lib.clone() && !out.iter().any(|g| g.package == p.name) { let g = all.goal(k, &l, true, false)?; out.push(Goal { only_check: true, ..g }) }
    }
    Ok(out)
}
/// What `check` looks at: the library and all programs.
pub fn everything(choice: &Choice) -> Res<Vec<Goal>> {
    let mut all = All::default();
    let of = chosen(&mut all, choice)?;
    all.resolve(&of, false)?;
    let (mut out, bins) = (vec![], bins(&all, &of, choice)?);
    for k in of {
        if choice.bin.is_none() && let Some(l) = all.packages[k].package.lib.clone() { out.push(all.goal(k, &l, true, false)?) }
        for (_, t) in bins.iter().filter(|b| b.0 == k) { if choice.bin.is_some() || has(&all, k, t) { out.push(all.goal(k, t, false, false)?) } }
    }
    Ok(out)
}
/// Is this in a file of the folder or of one in it?
fn says(folder: &Path, what: &[u8]) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|e| match e.file_type() {
        Ok(t) if t.is_dir() => says(&e.path(), what),
        _ => std::fs::read(e.path()).is_ok_and(|b| b.windows(what.len()).any(|w| w == what)),
    })
}
/// What `test` runs: the tests in the library and in each program, and each file in `tests`, all with what only tests need.
/// As in cargo, the programs and the examples must be right too, and nothing says if one has no tests. `check`: only look at the tests.
pub fn tests(choice: &Choice, check: bool) -> Res<Vec<Goal>> {
    let mut all = All::default();
    let of = chosen(&mut all, choice)?;
    all.resolve(&of, true)?;
    let mut out = vec![];
    let programs = bins(&all, &of, choice)?;
    for k in of {
        let mut p = all.packages[k].package.clone();
        for l in [&mut p.bins, &mut p.tests, &mut p.examples] { l.retain(|t| has(&all, k, t)) }
        // Who names a program wants its tests, whatever the package says.
        if choice.bin.is_some() { for (_, t) in programs.iter().filter(|b| b.0 == k) { out.push(all.goal(k, t, false, true)?) } continue }
        let tests: Vec<_> = p.tests.iter().filter(|t| t.test).collect();
        // cargo builds the programs for these. That takes time, so here they are built only if one asks for them, and else looked at.
        let mut bins = vec![];
        if !tests.is_empty() { for b in &p.bins { bins.push(all.goal(k, b, false, false)?) } }
        let folder = all.packages[k].folder.clone();
        let built = tests.iter().any(|t| says(here(folder.join(&t.path).parent().unwrap_or(&folder)), b"CARGO_BIN_EXE_"));
        if !built { if !check { out.extend(bins.iter().map(|b| Goal { only_check: true, ..b.clone() })) } bins.clear() }
        for t in p.examples.iter().filter(|t| !(check || t.test)) {
            let mut g = all.goal(k, t, false, true)?;
            (g.crates.is.bare, g.crates.is.main) = (true, true);
            out.push(Goal { only_check: true, ..g });
        }
        // For the examples in its doc comments cargo builds the library as others see it, even if there are none.
        if !check && p.doctest && let Some(l) = p.lib.as_ref().filter(|l| l.test) && !p.bins.iter().any(|b| b.test) && tests.is_empty() && p.examples.is_empty() { out.push(Goal { only_check: true, ..all.goal(k, l, true, false)? }) }
        for (t, is_lib) in p.lib.iter().map(|l| (l, true)).chain(p.bins.iter().chain(&p.examples).map(|b| (b, false))) {
            if !t.test && !(is_lib && p.doctest && !check) { continue }
            let mut g = all.goal(k, t, is_lib, t.test)?;
            g.crates.is.examples = is_lib && p.doctest;
            g.only_check = !t.test;
            out.push(g);
        }
        for t in tests { out.push(Goal { bins: bins.clone(), ..all.goal(k, t, false, true)? }) }
    }
    Ok(out)
}
