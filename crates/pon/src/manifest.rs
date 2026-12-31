//! What a `Cargo.toml` says, as cargo reads it. What Pon cannot do is an error that says so: nothing that changes the
//! program is passed over. Only what describes a package (`authors`, `license`, ..) means nothing here.
use crate::toml::{At, Entry, Item, Table, Value};

/// The newest Rust whose programs Pon takes.
const RUST: (u64, u64, u64) = (1, 100, 1);

#[derive(Debug, PartialEq)]
pub struct Fault { pub code: &'static str, pub at: At, pub message: String }
type Res<T> = Result<T, Fault>;
fn fault<T>(code: &'static str, at: At, message: impl Into<String>) -> Res<T> { Err(Fault { code, at, message: message.into() }) }
fn bad<T>(at: At, message: impl Into<String>) -> Res<T> { fault("wrong-manifest", at, message) }
fn no<T>(at: At, message: impl Into<String>) -> Res<T> { fault("unsupported", at, message) }

/// How files are looked for, from the folder of the package on. Whoever asks remembers what was asked.
pub trait Files {
    fn is_file(&self, path: &str) -> bool;
    /// The names in a folder and whether each is a folder, in order. None if there is no such folder.
    fn list(&self, path: &str) -> Vec<(String, bool)>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target { pub name: String, pub path: String, /** Are its tests run? */ pub test: bool, pub needs: Vec<String>, pub at: At }
#[derive(Clone, Debug, PartialEq)]
pub struct Dependency {
    /// What the program calls it, with `_`, and as it is written.
    pub name: String, pub key: String,
    pub package: String,
    pub path: Option<String>,
    pub version: Option<Wanted>,
    pub features: Vec<String>, pub default_features: bool, pub optional: bool,
    /// The path is from the folder of the workspace on.
    pub from_workspace: bool,
    pub at: At,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String, pub version: Version, pub default_run: Option<String>,
    pub lib: Option<Target>, /** Does cargo run the examples in its doc comments? */ pub doctest: bool, pub bins: Vec<Target>, pub tests: Vec<Target>, pub examples: Vec<Target>,
    pub dependencies: Vec<Dependency>, pub dev_dependencies: Vec<Dependency>,
    pub features: Vec<(String, Vec<String>)>,
    /// The folder of its workspace, if it says that.
    pub workspace: Option<String>,
    /// What describes it, for `env!`: the name of the variable, and what cargo puts into it.
    pub about: Vec<(&'static str, String)>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Workspace { pub members: Vec<(String, At)>, pub exclude: Vec<String>, pub default_members: Option<Vec<(String, At)>>, package: Table, dependencies: Table, has_lints: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version { pub main: (u64, u64, u64), pub pre: String, /** What stands after `+`, which changes nothing in the order. */ pub build: String }
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { let (a, b, c) = self.main; write!(f, "{a}.{b}.{c}{}{}{}{}", if self.pre.is_empty() { "" } else { "-" }, self.pre, if self.build.is_empty() { "" } else { "+" }, self.build) }
}
/// One number of a version: no sign, no zero before it.
fn number(s: &str) -> Option<u64> { if s.is_empty() || s.len() > 1 && s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) { None } else { s.parse().ok() } }
fn marks(s: &str, zeros: bool) -> bool { s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && (zeros || !p.bytes().all(|b| b.is_ascii_digit()) || number(p).is_some())) }
impl Version {
    pub fn read(s: &str) -> Option<Version> {
        let (s, build) = s.split_once('+').map_or((s, None), |(a, b)| (a, Some(b)));
        let (s, pre) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
        if build.is_some_and(|b| !marks(b, true)) || pre.is_some_and(|p| !marks(p, false)) { return None }
        let n: Vec<u64> = s.split('.').map(number).collect::<Option<_>>()?;
        let &[a, b, c] = &n[..] else { return None };
        Some(Version { main: (a, b, c), pre: pre.unwrap_or("").into(), build: build.unwrap_or("").into() })
    }
    fn order(&self, other: &Version) -> std::cmp::Ordering {
        let part = |a: &str, b: &str| match (number(a), number(b)) { (Some(a), Some(b)) => a.cmp(&b), (Some(_), None) => std::cmp::Ordering::Less, (None, Some(_)) => std::cmp::Ordering::Greater, _ => a.cmp(b) };
        self.main.cmp(&other.main).then_with(|| self.pre.is_empty().cmp(&other.pre.is_empty())).then_with(|| {
            let (mut a, mut b) = (self.pre.split('.'), other.pre.split('.'));
            loop { match (a.next(), b.next()) { (None, None) => return std::cmp::Ordering::Equal, (None, _) => return std::cmp::Ordering::Less, (_, None) => return std::cmp::Ordering::Greater, (Some(x), Some(y)) => if part(x, y).is_ne() { return part(x, y) } } }
        })
    }
}
/// The versions that a dependency can have: each from the first up to before the second, if there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted { pub text: String, parts: Vec<(Option<(Version, bool)>, Option<(Version, bool)>, Version)> }
impl Wanted {
    pub fn read(text: &str) -> Option<Wanted> {
        let mut parts = vec![];
        for p in text.split(',') {
            let p = p.trim();
            let all = Version { main: (0, 0, 0), pre: String::new(), build: String::new() };
            if matches!(p, "*" | "x" | "X") { parts.push((None, None, all)); continue }
            let op = ["<=", ">=", "<", ">", "=", "^", "~"].into_iter().find(|o| p.starts_with(o)).unwrap_or("");
            let rest = p[op.len()..].trim_start();
            let (rest, _) = rest.split_once('+').unwrap_or((rest, ""));
            let (nums, pre) = rest.split_once('-').map_or((rest, ""), |(a, b)| (a, b));
            let mut n: Vec<&str> = nums.split('.').collect();
            let star = n.len() > 1 && n.last().is_some_and(|l| matches!(*l, "*" | "x" | "X"));
            while n.len() > 1 && matches!(n.last(), Some(&("*" | "x" | "X"))) { n.pop(); }
            let n: Vec<u64> = n.into_iter().map(number).collect::<Option<_>>()?;
            if n.len() > 3 || !pre.is_empty() && (n.len() < 3 || !marks(pre, false)) || rest.ends_with('-') { return None }
            let at = |i: usize| n.get(i).copied().unwrap_or(0);
            let v = |main: (u64, u64, u64)| Version { main, pre: String::new(), build: String::new() };
            let low = Version { main: (at(0), at(1), at(2)), pre: pre.into(), build: String::new() };
            // The first version that has other numbers in the first `k` places.
            let after = |k: usize| v(match k { 1 => (at(0) + 1, 0, 0), 2 => (at(0), at(1) + 1, 0), _ => (at(0), at(1), at(2) + 1) });
            let given = n.len();
            let (from, to) = match op {
                "" | "^" if !star => { let k = if at(0) > 0 || given == 1 { 1 } else if at(1) > 0 || given == 2 { 2 } else { 3 }; (Some((low.clone(), true)), Some((after(k), false))) }
                "" | "=" if given < 3 => (Some((low.clone(), true)), Some((after(given), false))),
                "" | "=" => (Some((low.clone(), true)), Some((low.clone(), true))),
                "~" => (Some((low.clone(), true)), Some((after(given.min(2)), false))),
                ">=" => (Some((low.clone(), true)), None),
                ">" => (Some(if given < 3 { (after(given), true) } else { (low.clone(), false) }), None),
                "<" => (None, Some((low.clone(), false))),
                _ => (None, Some(if given < 3 { (after(given), false) } else { (low.clone(), true) })),
            };
            parts.push((from, to, low));
        }
        Some(Wanted { text: text.into(), parts })
    }
    pub fn takes(&self, v: &Version) -> bool {
        let all = self.parts.iter().all(|(from, to, _)| from.as_ref().is_none_or(|(f, same)| { let o = v.order(f); o.is_gt() || *same && o.is_eq() }) && to.as_ref().is_none_or(|(t, same)| { let o = v.order(t); o.is_lt() || *same && o.is_eq() }));
        // One before a release only counts if something like it was asked for.
        all && (v.pre.is_empty() || self.parts.iter().any(|p| p.2.main == v.main && !p.2.pre.is_empty()))
    }
}

fn text(i: &Item, what: &str) -> Res<String> { match &i.value { Value::Text(t) => Ok(t.clone()), v => bad(i.at, format!("`{what}` must be a string, not {v}")) } }
fn flag(i: &Item, what: &str) -> Res<bool> { match i.value { Value::Bool(b) => Ok(b), ref v => bad(i.at, format!("`{what}` must be `true` or `false`, not {v}")) } }
fn table<'a>(i: &'a Item, what: &str) -> Res<&'a Table> { match &i.value { Value::Table(t) => Ok(t), v => bad(i.at, format!("`{what}` must be a table, not {v}")) } }
fn texts(i: &Item, what: &str) -> Res<Vec<(String, At)>> {
    let Value::List(l) = &i.value else { return bad(i.at, format!("`{what}` must be an array of strings, not {}", i.value)) };
    l.iter().map(|t| Ok((text(t, what)?, t.at))).collect()
}
fn plain(l: Vec<(String, At)>) -> Vec<String> { l.into_iter().map(|t| t.0).collect() }
/// `key = { workspace = true }`: is that all it says?
fn inherits(i: &Item) -> bool { matches!(&i.value, Value::Table(t) if t.get("workspace").is_some_and(|w| w.value == Value::Bool(true))) }
fn unknown<T>(e: &Entry, of: &str) -> Res<T> { no(e.key_at, format!("Pon does not know `{}` in `{of}`; leave it out", e.key)) }

pub fn check_name(name: &str, at: At, what: &str) -> Res<()> {
    let Some(first) = name.chars().next() else { return bad(at, format!("the name of a {what} cannot be empty")) };
    // cargo takes the last two for a program, though rustc then does not.
    let bad = |at, m: String| if what == "package" { bad(at, m) } else { no(at, m) };
    if first.is_ascii_digit() { return bad(at, format!("the name of a {what} cannot begin with a digit, as `{name}` does")) }
    if first == '-' { return bad(at, format!("the name of a {what} cannot begin with `-`, as `{name}` does")) }
    if !name.is_ascii() { return no(at, format!("the name of a {what} can only have the letters a to z here, unlike `{name}`")) }
    match name.chars().find(|c| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_')) { Some(c) => bad(at, format!("the name of a {what} cannot have `{c}` in it, as `{name}` does")), None => Ok(()) }
}

/// The part `[workspace]`.
pub fn workspace(root: &Table) -> Res<Option<Workspace>> {
    let Some(w) = root.get("workspace") else { return Ok(None) };
    let mut out = Workspace::default();
    for e in &table(w, "workspace")?.entries {
        let what = format!("workspace.{}", e.key);
        match &*e.key {
            "members" => out.members = texts(&e.item, &what)?,
            "exclude" => out.exclude = plain(texts(&e.item, &what)?),
            "default-members" => out.default_members = Some(texts(&e.item, &what)?),
            "package" => out.package = table(&e.item, &what)?.clone(),
            "dependencies" => {
                out.dependencies = table(&e.item, &what)?.clone();
                // Also one that nobody uses must be right, but only who uses it needs that it is supported.
                for d in &out.dependencies.entries {
                    match dependency(&d.key, d.key_at, &d.item) { Ok(d) if d.optional => return bad(d.at, "a dependency of the workspace cannot be `optional` there"), Err(f) if f.code == "wrong-manifest" => return Err(f), _ => {} }
                }
            }
            "resolver" => resolver(&e.item)?,
            "lints" => { lints(&e.item, &what)?; out.has_lints = true }
            "metadata" => {}
            _ => return unknown(e, "[workspace]"),
        }
    }
    Ok(Some(out))
}
fn resolver(i: &Item) -> Res<()> { if matches!(&*text(i, "resolver")?, "1" | "2" | "3") { Ok(()) } else { bad(i.at, "`resolver` can be \"1\", \"2\" or \"3\"") } }
/// Those that make an error of something are not known here, and all others only warn.
fn lints(i: &Item, what: &str) -> Res<()> {
    for tool in &table(i, what)?.entries {
        if tool.key == "workspace" { continue }
        for l in &table(&tool.item, &format!("{what}.{}", tool.key))?.entries {
            let level = match &l.item.value { Value::Table(t) => t.get("level").unwrap_or(&l.item), _ => &l.item };
            let is = text(level, &l.key)?;
            if !matches!(&*is, "allow" | "warn" | "deny" | "forbid") { return bad(level.at, format!("`{}` can be \"allow\", \"warn\", \"deny\" or \"forbid\"", l.key)) }
            if tool.key == "rust" && matches!(&*is, "deny" | "forbid") && l.key != "unsafe_code" { return no(level.at, format!("`{is}` of `{}` makes errors of warnings, which Pon does only for `#![{is}({})]` in the program", l.key, l.key)) }
        }
    }
    Ok(())
}
fn profile(i: &Item) -> Res<()> {
    let all = &table(i, "profile")?;
    for p in &all.entries {
        let checks = match &*p.key { "dev" | "test" => Some(true), "release" | "bench" => Some(false), _ => None };
        let usual = checks.is_some() || p.key == "doc";
        let own = table(&p.item, &p.key)?;
        match own.get("inherits") {
            Some(i) if usual => return bad(i.at, format!("`{}` is a profile of cargo itself, so it cannot say `inherits`", p.key)),
            None if !usual => return bad(p.key_at, format!("the profile `{}` needs `inherits`, as in `inherits = \"release\"`", p.key)),
            _ => {}
        }
        for e in &own.entries {
            let i = &e.item;
            // A number, a flag, or one of these words.
            let one_of = |most: i64, flags: bool, words: &[&str]| match &i.value {
                Value::Whole(n) if (0..=most).contains(n) => Ok(()),
                Value::Bool(_) if flags => Ok(()),
                Value::Text(t) if words.contains(&&**t) => Ok(()),
                // rustc would say it, once this profile is used.
                Value::Whole(n) if e.key == "opt-level" => no(i.at, format!("`opt-level` cannot be {n}")),
                Value::Text(t) if matches!(&*e.key, "lto" | "strip") => no(i.at, format!("`{}` cannot be \"{t}\"", e.key)),
                v => bad(i.at, format!("`{}` cannot be {v}", e.key)),
            };
            match &*e.key {
                "opt-level" => one_of(3, false, &["s", "z"])?,
                "debug" => one_of(2, true, &["none", "limited", "full", "line-tables-only", "line-directives-only"])?,
                "lto" => one_of(-1, true, &["off", "thin", "fat"])?,
                "strip" => one_of(-1, true, &["none", "debuginfo", "symbols"])?,
                "codegen-units" => match i.value { Value::Whole(n) if (1..=u32::MAX as i64).contains(&n) => {} Value::Whole(0) => return no(i.at, "`codegen-units` must be a number from 1 on"), ref v => return bad(i.at, format!("`codegen-units` must be a number from 1 on, not {v}")) },
                "incremental" | "rpath" => { flag(i, &e.key)?; }
                "split-debuginfo" => { text(i, "split-debuginfo")?; }
                "inherits" => { let of = text(i, "inherits")?; if of == p.key || !matches!(&*of, "dev" | "release" | "test" | "bench") && all.get(&of).is_none() { return bad(i.at, format!("there is no other profile `{of}`")) } }
                "debug-assertions" | "overflow-checks" if checks == Some(flag(i, &e.key)?) => {}
                "debug-assertions" | "overflow-checks" => return no(e.key_at, format!("Pon checks for overflow and `debug_assert!` always without `--release` and never with it; leave out `{}`", e.key)),
                "panic" if text(i, "panic")? == "unwind" => {}
                "panic" => return no(e.key_at, "`panic = \"abort\"` would end a program with another code; leave it out"),
                "package" | "build-override" => return no(e.key_at, format!("one profile counts for all packages here; leave out `{}`", e.key)),
                _ => return unknown(e, &format!("[profile.{}]", p.key)),
            }
        }
    }
    Ok(())
}
/// Are there the files of `[[bench]]`? Nothing else of them counts here.
fn others(i: &Item, key: &str, folder: &str, files: &dyn Files) -> Res<()> {
    let Value::List(l) = &i.value else { return bad(i.at, format!("write `[[{key}]]`, once for each, not `[{key}]`")) };
    for i in l {
        let t = table(i, key)?;
        let Some(name) = t.get("name") else { return bad(i.at, format!("`[[{key}]]` needs a `name`")) };
        let n = text(name, "name")?;
        if t.get("path").is_none() && ![format!("{folder}/{n}.rs"), format!("{folder}/{n}/main.rs")].iter().any(|f| files.is_file(f)) { return bad(name.at, format!("there is no file `{folder}/{n}.rs` or `{folder}/{n}/main.rs`; say with `path` where it is")) }
        if let Some(i) = t.get("test") && flag(i, "test")? { return no(i.at, format!("tests in a `[[{key}]]` are not supported")) }
    }
    Ok(())
}
/// Is each feature called as it can be, and does each name features and dependencies that there are? What it names in other packages is asked later.
fn features(f: &Table, needs: &[Dependency], tests: &[Dependency]) -> Res<Vec<(String, Vec<String>)>> {
    let mut out = vec![];
    let of = |n: &str| needs.iter().find(|d| d.key == n);
    // Those that some feature names with `dep:` are no features themselves.
    let named = |n: &str| f.entries.iter().any(|e| matches!(&e.item.value, Value::List(l) if l.iter().any(|v| matches!(&v.value, Value::Text(t) if t.strip_prefix("dep:") == Some(n)))));
    for e in &f.entries {
        let k = &*e.key;
        if k.is_empty() || k.starts_with(['-', '+', '.']) || k.contains(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-' | '+' | '.')) { return bad(e.key_at, format!("`{k}` cannot be the name of a feature: it has letters, digits and `_`, and after the first also `-`, `+` and `.`")) }
        let list = texts(&e.item, k)?;
        for (v, at) in &list {
            let wrong = |why: String| bad(*at, format!("the feature `{k}` names `{v}`, but {why}"));
            let optional = |n: &str| match of(n) {
                Some(d) if d.optional => Ok(()),
                Some(_) => wrong(format!("the dependency `{n}` is not `optional`")),
                None => wrong(format!("there is no dependency `{n}`")),
            };
            if let Some(d) = v.strip_prefix("dep:") {
                if d.contains('/') { wrong("`dep:` and `/` cannot stand together".into())? }
                optional(d)?
            } else if let Some((d, more)) = v.split_once('/') {
                if more.contains('/') || more.starts_with("dep:") { wrong("behind `/` comes a feature of the dependency".into())? }
                if let Some(d) = d.strip_suffix('?') { optional(d)? } else if of(d).is_none() && !tests.iter().any(|t| t.key == d) { wrong(format!("there is no dependency `{d}`"))? }
            } else if v == k { wrong("that is itself".into())? }
            else if f.get(v).is_none() {
                if of(v).is_some() && named(v) { wrong(format!("the dependency is no feature here, since another one says `dep:{v}`"))? }
                if of(v).is_none() { wrong("there is no such feature".into())? }
                optional(v)?
            }
        }
        out.push((k.into(), plain(list)));
    }
    if let Some(d) = needs.iter().find(|d| d.optional && f.get(&d.key).is_some() && !named(&d.key)) { return bad(d.at, format!("the feature `{}` hides this dependency, so that no feature wants it; say `dep:{}` in one", d.key, d.key)) }
    Ok(out)
}

/// The part `[package]` and what belongs to it. `ws`: the workspace that it is in. None if this file has only a `[workspace]`.
pub fn package(root: &Table, ws: Option<&Workspace>, files: &dyn Files) -> Res<Option<Package>> {
    for e in &root.entries {
        match &*e.key {
            "package" | "workspace" | "lib" | "bin" | "test" | "example" | "dependencies" | "dev-dependencies" | "features" => {}
            // `pon` builds none of them.
            "bench" => others(&e.item, "bench", "benches", files)?,
            "build-dependencies" => if let Err(f) = dependencies(Some(&e.item), &e.key, ws) && f.code == "wrong-manifest" { return Err(f) },
            "badges" => {}
            "profile" => profile(&e.item)?,
            "lints" => {
                lints(&e.item, "lints")?;
                if let Some(w) = table(&e.item, "lints")?.get("workspace") {
                    if !flag(w, "workspace")? { return bad(w.at, "`workspace` can only be `true`") }
                    if !ws.is_some_and(|w| w.has_lints) { return bad(w.at, "there is no `[workspace.lints]` in a workspace around this package") }
                    if table(&e.item, "lints")?.entries.len() > 1 { return bad(w.at, "with `workspace = true`, nothing else can stand in `[lints]`") }
                }
            }
            "patch" | "replace" => return no(e.key_at, format!("`[{}]` is not supported: name the package with `path` where it is a dependency", e.key)),
            "target" => return no(e.key_at, "dependencies for some systems only (`[target.'..']`) are not supported"),
            "project" => return bad(e.key_at, "`[project]` is called `[package]`"),
            "dev_dependencies" | "build_dependencies" => return bad(e.key_at, format!("`{}` is written `{}`", e.key, e.key.replace('_', "-"))),
            _ => return unknown(e, "Cargo.toml"),
        }
    }
    let Some(p) = root.get("package") else {
        if let Some(e) = root.entries.iter().find(|e| !matches!(&*e.key, "workspace" | "profile" | "badges")) { return bad(e.key_at, format!("`{}` needs a `[package]` in the same file", e.key)) }
        if root.get("workspace").is_none() { return bad((0, 0), "there is neither a `[package]` nor a `[workspace]` in this file") }
        return Ok(None);
    };
    let (at, p) = (p.at, table(p, "package")?);
    // What a workspace says for all its members.
    let shared = |e: &Entry| -> Res<Item> {
        if !inherits(&e.item) { return Ok(e.item.clone()) }
        let Some(ws) = ws else { return bad(e.item.at, format!("`{}.workspace` needs a workspace around this package", e.key)) };
        ws.package.get(&e.key).map(|i| Item { at: e.item.at, value: i.value.clone() }).ok_or_else(|| Fault { code: "wrong-manifest", at: e.item.at, message: format!("the workspace says no `{}` in its `[workspace.package]`", e.key) })
    };
    let mut about = ["CARGO_PKG_AUTHORS", "CARGO_PKG_DESCRIPTION", "CARGO_PKG_HOMEPAGE", "CARGO_PKG_REPOSITORY", "CARGO_PKG_LICENSE", "CARGO_PKG_LICENSE_FILE", "CARGO_PKG_README", "CARGO_PKG_RUST_VERSION"].map(|n| (n, String::new()));
    let (mut name, mut version, mut edition, mut default_run, mut auto, mut build, mut workspace) = (None, None, None, None, [true; 4], None, None);
    let (mut readme, mut far, mut oldest) = (None, vec![], None);
    for e in &p.entries {
        let i = &shared(e)?;
        match &*e.key {
            "name" => name = Some((text(i, "name")?, i.at)),
            "version" => { let t = text(i, "version")?; version = Some(Version::read(&t).ok_or_else(|| Fault { code: "wrong-manifest", at: i.at, message: format!("`{t}` is no version, as `1.2.3` is one") })?) }
            "edition" => edition = Some((text(i, "edition")?, i.at)),
            "default-run" => default_run = Some((text(i, "default-run")?, i.at)),
            "autolib" => auto[0] = flag(i, "autolib")?,
            "autobins" => auto[1] = flag(i, "autobins")?,
            "autotests" => auto[2] = flag(i, "autotests")?,
            "build" => { if i.value != Value::Bool(false) { return no(i.at, "a program that runs before the build (`build = ..`) is not supported") } build = Some(()) }
            "links" => return no(e.key_at, "`links` is for libraries that are not in Rust, which Pon cannot use"),
            "workspace" => workspace = Some(text(i, "workspace")?),
            "rust-version" => {
                let t = text(i, "rust-version")?;
                let n: Option<Vec<u64>> = t.split('.').map(number).collect();
                let Some(n) = n.filter(|n| (1..=3).contains(&n.len())) else { return bad(i.at, format!("`{t}` is no version of Rust, as `1.85` is one")) };
                if (n[0], n.get(1).copied().unwrap_or(0), n.get(2).copied().unwrap_or(0)) > RUST { return no(i.at, format!("this package asks for Rust {t}, and Pon knows {}.{}", RUST.0, RUST.1)) }
                oldest = Some(((n[0], n.get(1).copied().unwrap_or(0)), i.at));
                about[7].1 = t;
            }
            "authors" => about[0].1 = plain(texts(i, "authors")?).join(":"),
            "description" | "homepage" | "repository" | "license" => { let t = text(i, &e.key)?; about.iter_mut().find(|a| a.0[10..].eq_ignore_ascii_case(&e.key)).unwrap().1 = t }
            // Its path is another one here than where the workspace says it.
            "license-file" | "readme" if inherits(&e.item) => far.push(format!("CARGO_PKG_{}", e.key.to_uppercase().replace('-', "_"))),
            "license-file" => about[5].1 = text(i, "license-file")?,
            "readme" => readme = Some(match i.value { Value::Bool(true) => "README.md".into(), Value::Bool(false) => String::new(), _ => text(i, "readme")? }),
            "documentation" => { text(i, "documentation")?; }
            "keywords" | "categories" | "exclude" | "include" => { texts(i, &e.key)?; }
            "publish" => if !matches!(i.value, Value::Bool(_)) { texts(i, "publish")?; },
            "autoexamples" => auto[3] = flag(i, "autoexamples")?,
            "autobenches" => { flag(i, "autobenches")?; }
            "metadata" => {}
            "resolver" => resolver(i)?,
            _ => return unknown(e, "[package]"),
        }
    }
    let Some((name, name_at)) = name else { return bad(at, "`[package]` needs a `name`") };
    check_name(&name, name_at, "package")?;
    match edition {
        Some((e, _)) if e == "2024" => {}
        Some((_, at)) => return no(at, "Pon only knows the edition \"2024\" of Rust"),
        None => return no(at, "`[package]` needs `edition = \"2024\"`, the only one that Pon knows"),
    }
    if let Some((_, at)) = oldest.filter(|o| o.0 < (1, 85)) { return bad(at, format!("there is the edition 2024 only since Rust 1.85, and this package says that Rust {} is enough", about[7].1)) }
    if build.is_none() && files.is_file("build.rs") { return no(name_at, "there is a `build.rs`, and a program that runs before the build is not supported") }

    about[6].1 = readme.or_else(|| ["README.md", "README.txt", "README"].into_iter().find(|f| files.is_file(f)).map(|f| f.into())).unwrap_or_default();
    let about: Vec<_> = about.into_iter().filter(|a| !far.iter().any(|f| f == a.0)).collect();
    let (lib, doctest) = lib(root.get("lib"), &name, name_at, auto[0], files)?;
    let main = ("src/main.rs", &*name);
    let bins = targets(root.get("bin"), "bin", "src/bin", Some(main), name_at, auto[1], files)?;
    let tests = targets(root.get("test"), "test", "tests", None, name_at, auto[2], files)?;
    let examples = targets(root.get("example"), "example", "examples", None, name_at, auto[3], files)?;
    if lib.is_none() && bins.is_empty() && tests.is_empty() && examples.is_empty() { return bad(at, "there is nothing to build: no `src/main.rs`, `src/lib.rs` or `src/bin/..`, and none is named here") }
    if let Some((d, at)) = &default_run && !bins.iter().any(|b| b.name == *d) { return bad(*at, format!("there is no program `{d}` in this package")) }
    let list = |key: &str| dependencies(root.get(key), key, ws);
    let (dependencies, dev_dependencies) = (list("dependencies")?, list("dev-dependencies")?);
    if let Some(d) = dev_dependencies.iter().find(|d| d.optional) { return bad(d.at, "a dependency of the tests cannot be `optional`") }
    let features = match root.get("features") { None => vec![], Some(f) => features(table(f, "features")?, &dependencies, &dev_dependencies)? };
    let version = version.unwrap_or(Version { main: (0, 0, 0), pre: String::new(), build: String::new() });
    Ok(Some(Package { name, version, default_run: default_run.map(|d| d.0), lib, doctest, bins, tests, examples, dependencies, dev_dependencies, features, workspace, about }))
}

#[derive(Default)]
struct Said { name: Option<(String, At)>, path: Option<(String, At)>, test: Option<bool>, doctest: Option<bool>, needs: Vec<String> }
/// What `[lib]`, `[[bin]]`, `[[test]]` and `[[example]]` can say.
fn target(t: &Table, of: &str) -> Res<Said> {
    let mut s = Said::default();
    for e in &t.entries {
        let i = &e.item;
        match &*e.key {
            "name" => s.name = Some((text(i, "name")?, i.at)),
            "path" => s.path = Some((text(i, "path")?, i.at)),
            "test" => s.test = Some(flag(i, "test")?),
            "doctest" => s.doctest = Some(flag(i, "doctest")?),
            "bench" | "doc" | "doc-scrape-examples" => { flag(i, &e.key)?; }
            "harness" => if !flag(i, "harness")? { return no(i.at, "tests without the usual program around them (`harness = false`) are not supported") },
            "proc-macro" | "proc_macro" => if flag(i, "proc-macro")? { return no(i.at, "procedural macros are not supported") },
            "crate-type" | "crate_type" if of == "[[bin]]" => return bad(e.key_at, format!("a program cannot have a `{}`", e.key)),
            "crate-type" | "crate_type" if of != "[lib]" => return no(e.key_at, format!("`{}` is only supported for the library", e.key)),
            "crate-type" | "crate_type" => if let Some(t) = texts(i, "crate-type")?.into_iter().find(|t| !matches!(&*t.0, "lib" | "rlib")) { return no(t.1, format!("a library of the kind `{}` is not supported, only `lib`", t.0)) },
            "edition" => if text(i, "edition")? != "2024" { return no(i.at, "Pon only knows the edition \"2024\" of Rust") },
            "required-features" => s.needs = plain(texts(i, "required-features")?),
            _ => return unknown(e, of),
        }
    }
    Ok(s)
}
fn lib(given: Option<&Item>, package: &str, at: At, auto: bool, files: &dyn Files) -> Res<(Option<Target>, bool)> {
    let usual = package.replace('-', "_");
    let there = files.is_file("src/lib.rs");
    let Some(l) = given else { return Ok(((auto && there).then(|| Target { name: usual, path: "src/lib.rs".into(), test: true, needs: vec![], at }), true)) };
    let Said { name, path, test, doctest, .. } = target(table(l, "lib")?, "[lib]")?;
    if let Some((n, at)) = &name { check_name(n, *at, "library")?; if n.contains('-') { return bad(*at, format!("the name of a library cannot have `-` in it; write `{}`", n.replace('-', "_"))) } }
    if let n = name.as_ref().map_or(&usual, |n| &n.0) && matches!(&**n, "std" | "core" | "alloc" | "test" | "proc_macro") { return no(name.as_ref().map_or(at, |n| n.1), format!("a library called `{n}` would hide a crate of Rust")) }
    let path = match path {
        Some((p, at)) => if files.is_file(&p) { p } else { return bad(at, format!("there is no file `{p}`")) },
        None if there => "src/lib.rs".into(),
        None => return bad(l.at, "there is a `[lib]` but no file `src/lib.rs`"),
    };
    Ok((Some(Target { name: name.map_or(usual, |n| n.0), path, test: test.unwrap_or(true), needs: vec![], at: l.at }), doctest.unwrap_or(true)))
}
/// The programs, the files of tests or the examples. `folder`: where they are looked for, as `x.rs` and `x/main.rs`.
fn targets(given: Option<&Item>, key: &str, folder: &str, main: Option<(&str, &str)>, at: At, auto: bool, files: &dyn Files) -> Res<Vec<Target>> {
    // Of an example the tests only count if it says so.
    let (what, usual) = match key { "bin" => ("program", true), "test" => ("file of tests", true), _ => ("example", false) };
    let mut found: Vec<(String, String)> = main.filter(|m| files.is_file(m.0)).map(|m| (m.1.to_string(), m.0.to_string())).into_iter().collect();
    for (n, is_folder) in files.list(folder) {
        if n.starts_with('.') { continue }
        if is_folder { if files.is_file(&format!("{folder}/{n}/main.rs")) { found.push((n.clone(), format!("{folder}/{n}/main.rs"))) } }
        else if let Some(s) = n.strip_suffix(".rs") { found.push((s.into(), format!("{folder}/{n}"))) }
    }
    let mut out: Vec<Target> = vec![];
    if let Some(g) = given {
        let Value::List(l) = &g.value else { return bad(g.at, format!("write `[[{key}]]`, once for each, not `[{key}]`")) };
        for i in l {
            let Said { name, path, test, needs, .. } = target(table(i, key)?, &format!("[[{key}]]"))?;
            let Some((name, name_at)) = name else { return bad(i.at, format!("`[[{key}]]` needs a `name`")) };
            check_name(&name, name_at, what)?;
            let path = match path {
                Some((p, at)) => if files.is_file(&p) { p } else { return no(at, format!("there is no file `{p}`")) },
                None => {
                    let mut all = found.iter().filter(|f| f.0 == name);
                    match (all.next(), all.next()) { (Some(f), None) => f.1.clone(), (Some(a), Some(b)) => return bad(name_at, format!("`{name}` can be `{}` or `{}`; say which with `path`", a.1, b.1)), _ => return bad(name_at, format!("there is no file `{folder}/{name}.rs` or `{folder}/{name}/main.rs`; say with `path` where it is")) }
                }
            };
            out.push(Target { name, path, test: test.unwrap_or(usual), needs, at: name_at });
        }
    }
    let named = out.len();
    if auto { for (name, path) in found { if !out[..named].iter().any(|t| t.name == name || t.path == path) { out.push(Target { name, path, test: usual, needs: vec![], at }) } } }
    for (i, t) in out.iter().enumerate() {
        if let Some(o) = out[..i].iter().find(|o| o.name == t.name) { return bad(t.at, format!("two have the name `{}`: `{}` and `{}`", t.name, o.path, t.path)) }
        check_name(&t.name, t.at, what)?;
        if key == "bin" && matches!(&*t.name, "build" | "deps" | "examples" | "incremental") { return bad(t.at, format!("a program cannot be called `{}`: cargo has a folder of this name", t.name)) }
    }
    out[named..].sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}
fn dependencies(given: Option<&Item>, key: &str, ws: Option<&Workspace>) -> Res<Vec<Dependency>> {
    let Some(g) = given else { return Ok(vec![]) };
    let mut out: Vec<Dependency> = vec![];
    for e in &table(g, key)?.entries {
        check_name(&e.key, e.key_at, "dependency")?;
        let d = if inherits(&e.item) {
            let Some(ws) = ws else { return bad(e.item.at, format!("`{}.workspace` needs a workspace around this package", e.key)) };
            let Some(of) = ws.dependencies.get(&e.key) else { return bad(e.item.at, format!("the workspace has no `{}` in its `[workspace.dependencies]`", e.key)) };
            let mut d = dependency(&e.key, e.key_at, &Item { at: e.item.at, value: of.value.clone() })?;
            d.from_workspace = true;
            for o in &table(&e.item, &e.key)?.entries {
                match &*o.key {
                    "workspace" => {}
                    "features" => d.features.extend(plain(texts(&o.item, "features")?)),
                    "optional" => d.optional = flag(&o.item, "optional")?,
                    "default-features" => if flag(&o.item, "default-features")? { d.default_features = true } else if d.default_features { return no(o.item.at, "the workspace has the default features of it, so they cannot be left out here, and cargo passes over this") },
                    _ => return no(o.key_at, format!("`{}` means nothing beside `workspace = true`, and cargo passes over it; leave it out", o.key)),
                }
            }
            d
        } else { dependency(&e.key, e.key_at, &e.item)? };
        if let Some(o) = out.iter().find(|o| o.name == d.name) { return bad(d.at, format!("two dependencies are called `{}` in the program", o.name)) }
        out.push(d);
    }
    Ok(out)
}
fn dependency(key: &str, at: At, i: &Item) -> Res<Dependency> {
    let mut d = Dependency { name: key.replace('-', "_"), key: key.into(), package: key.into(), path: None, version: None, features: vec![], default_features: true, optional: false, from_workspace: false, at };
    let version = |i: &Item| -> Res<Option<Wanted>> { let t = text(i, "version")?; Wanted::read(&t).map(Some).ok_or_else(|| Fault { code: "wrong-manifest", at: i.at, message: format!("`{t}` says no versions, as `1.2` or `>=1.2, <3` do") }) };
    if let Value::Text(_) = &i.value { d.version = version(i)?; return Ok(d) }
    let Value::Table(t) = &i.value else { return bad(i.at, format!("a dependency is a version, as in `{key} = \"1.2\"`, or a table, as in `{key} = {{ path = \"../{key}\" }}`")) };
    for e in &t.entries {
        match &*e.key {
            "version" => d.version = version(&e.item)?,
            "path" => d.path = Some(text(&e.item, "path")?),
            "package" => { d.package = text(&e.item, "package")?; check_name(&d.package, e.item.at, "package")? }
            "features" => d.features = plain(texts(&e.item, "features")?),
            "default-features" => d.default_features = flag(&e.item, "default-features")?,
            "optional" => d.optional = flag(&e.item, "optional")?,
            "public" => { flag(&e.item, "public")?; }
            "workspace" => return bad(e.item.at, "`workspace` can only be `true`"),
            "git" | "branch" | "tag" | "rev" => return no(e.key_at, format!("dependencies from git are not supported: get the files of `{key}` and name their folder with `path`")),
            "registry" | "registry-index" => return no(e.key_at, "other registries than crates.io are not supported"),
            _ => return unknown(e, key),
        }
    }
    if d.path.is_none() && d.version.is_none() { return bad(i.at, format!("`{key}` needs a `path` or a `version`")) }
    Ok(d)
}
