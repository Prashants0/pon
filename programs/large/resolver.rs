//! Package resolver: semantic versions, requirements, backtracking resolution with
//! explanations, lock files and install order.

use std::cell::{Cell, RefCell};
use std::cmp::{Ordering, Reverse};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::ParseIntError;
use std::rc::{Rc, Weak};
use std::str::FromStr;

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tag {
    Number(u64),
    Word(String),
}

impl PartialOrd for Tag {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Tag {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Tag::Number(a), Tag::Number(b)) => a.cmp(b),
            (Tag::Number(_), Tag::Word(_)) => Ordering::Less,
            (Tag::Word(_), Tag::Number(_)) => Ordering::Greater,
            (Tag::Word(a), Tag::Word(b)) => a.cmp(b),
        }
    }
}

#[derive(Debug, Clone, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<Tag>,
    build: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Number { text: String, source: ParseIntError },
    Parts(usize),
    EmptyTag,
    Operator(String),
    Line { line: usize, inner: Box<ParseError> },
    Missing(&'static str),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Number { text, source } => write!(f, "'{text}' is not a number: {source}"),
            ParseError::Parts(n) => write!(f, "a version has three parts, not {n}"),
            ParseError::EmptyTag => f.write_str("empty pre-release tag"),
            ParseError::Operator(s) => write!(f, "unknown operator in '{s}'"),
            ParseError::Line { line, inner } => write!(f, "line {line}: {inner}"),
            ParseError::Missing(what) => write!(f, "missing {what}"),
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ParseError::Number { source, .. } => Some(source),
            ParseError::Line { inner, .. } => Some(inner.as_ref()),
            _ => None,
        }
    }
}

fn number(text: &str) -> Result<u64, ParseError> {
    text.parse().map_err(|source| ParseError::Number { text: text.to_string(), source })
}

impl Version {
    fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version { major, minor, patch, pre: Vec::new(), build: None }
    }

    fn core(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }

    fn is_pre(&self) -> bool {
        !self.pre.is_empty()
    }

    /// The first version that a caret requirement excludes.
    fn next_breaking(&self) -> Version {
        match self.core() {
            (0, 0, p) => Version::new(0, 0, p + 1),
            (0, m, _) => Version::new(0, m + 1, 0),
            (m, _, _) => Version::new(m + 1, 0, 0),
        }
    }
}

impl FromStr for Version {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, ParseError> {
        let (s, build) = match s.split_once('+') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (s, None),
        };
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (s, None),
        };
        let parts = core.split('.').map(number).collect::<Result<Vec<u64>, _>>()?;
        let &[major, minor, patch] = parts.as_slice() else {
            return Err(ParseError::Parts(parts.len()));
        };
        let mut tags = Vec::new();
        for part in pre.into_iter().flat_map(|p| p.split('.')) {
            tags.push(match part.parse::<u64>() {
                _ if part.is_empty() => return Err(ParseError::EmptyTag),
                Ok(n) => Tag::Number(n),
                Err(_) => Tag::Word(part.to_string()),
            });
        }
        Ok(Version { major, minor, patch, pre: tags, build })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, t) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match t {
                Tag::Number(n) => write!(f, "{n}")?,
                Tag::Word(w) => f.write_str(w)?,
            }
        }
        match &self.build {
            Some(b) => write!(f, "+{b}"),
            None => Ok(()),
        }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core().cmp(&other.core()).then_with(|| match (self.is_pre(), other.is_pre()) {
            (false, false) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (true, true) => self.pre.cmp(&other.pre),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Hash for Version {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.core().hash(state);
        self.pre.len().hash(state);
    }
}

// ---------------------------------------------------------------------------
// Requirements
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmp {
    Exact,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Caret,
    Tilde,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparator {
    op: Cmp,
    version: Version,
    precision: usize,
}

impl Comparator {
    fn matches(&self, v: &Version) -> bool {
        let w = &self.version;
        match self.op {
            Cmp::Exact => match self.precision {
                1 => v.major == w.major,
                2 => (v.major, v.minor) == (w.major, w.minor),
                _ => v == w,
            },
            Cmp::Less => v < w,
            Cmp::LessEq => v <= w,
            Cmp::Greater => v > w,
            Cmp::GreaterEq => v >= w,
            Cmp::Caret => v >= w && *v < w.next_breaking(),
            Cmp::Tilde if self.precision == 1 => v >= w && v.major == w.major,
            Cmp::Tilde => v >= w && (v.major, v.minor) == (w.major, w.minor),
        }
    }
}

impl FromStr for Comparator {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        const OPERATORS: [(&str, Cmp); 7] = [
            ("<=", Cmp::LessEq),
            (">=", Cmp::GreaterEq),
            ("<", Cmp::Less),
            (">", Cmp::Greater),
            ("=", Cmp::Exact),
            ("^", Cmp::Caret),
            ("~", Cmp::Tilde),
        ];
        let s = s.trim();
        let (op, rest) = OPERATORS
            .iter()
            .find_map(|&(sym, op)| Some((op, s.strip_prefix(sym)?)))
            .unwrap_or((Cmp::Caret, s));
        let rest = rest.trim_start();
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(ParseError::Operator(s.to_string()));
        }
        let precision = rest.split(['-', '+']).next().unwrap_or("").split('.').count();
        let full = match precision {
            1 => format!("{rest}.0.0"),
            2 => format!("{rest}.0"),
            _ => rest.to_string(),
        };
        Ok(Comparator { op, version: full.parse()?, precision })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Requirement {
    all: Vec<Comparator>,
}

impl Requirement {
    fn matches(&self, v: &Version) -> bool {
        let named_pre = || self.all.iter().any(|c| c.version.is_pre() && c.version.core() == v.core());
        self.all.iter().all(|c| c.matches(v)) && (!v.is_pre() || named_pre())
    }
}

impl FromStr for Requirement {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, ParseError> {
        if s.trim() == "*" {
            return Ok(Requirement::default());
        }
        s.split(',').map(str::parse).collect::<Result<Vec<Comparator>, _>>().map(|all| Requirement { all })
    }
}

impl fmt::Display for Requirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.all.is_empty() {
            return f.pad("*");
        }
        let text: Vec<String> = self
            .all
            .iter()
            .map(|c| {
                let sign = match c.op {
                    Cmp::Exact => "=",
                    Cmp::Less => "<",
                    Cmp::LessEq => "<=",
                    Cmp::Greater => ">",
                    Cmp::GreaterEq => ">=",
                    Cmp::Caret => "^",
                    Cmp::Tilde => "~",
                };
                format!("{sign}{}", c.version)
            })
            .collect();
        f.pad(&text.join(", "))
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

pub type Name = String;

#[derive(Debug, Clone)]
struct Dependency {
    name: Name,
    req: Requirement,
    optional: bool,
}

#[derive(Debug)]
struct Release {
    version: Version,
    deps: Vec<Dependency>,
    yanked: bool,
}

/// Where releases come from; lets tests count requests.
trait Source {
    fn releases(&self, name: &str) -> Option<&[Release]>;

    fn exists(&self, name: &str) -> bool {
        self.releases(name).is_some()
    }
}

#[derive(Debug, Default)]
struct Registry {
    packages: BTreeMap<Name, Vec<Release>>,
}

impl Registry {
    /// One release per line: `name version [yanked] : dep req; dep? req`
    fn parse(text: &str) -> Result<Registry, ParseError> {
        let mut registry = Registry::default();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            registry.add(line).map_err(|e| ParseError::Line { line: i + 1, inner: Box::new(e) })?;
        }
        for releases in registry.packages.values_mut() {
            releases.sort_by(|a, b| b.version.cmp(&a.version));
        }
        Ok(registry)
    }

    fn add(&mut self, line: &str) -> Result<(), ParseError> {
        let (head, deps) = line.split_once(':').unwrap_or((line, ""));
        let mut words = head.split_whitespace();
        let name = words.next().ok_or(ParseError::Missing("name"))?;
        let version = words.next().ok_or(ParseError::Missing("version"))?.parse()?;
        let yanked = words.next() == Some("yanked");
        let deps = deps
            .split(';')
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| {
                let (name, req) = d.split_once(' ').ok_or(ParseError::Missing("requirement"))?;
                let bare = name.trim_end_matches('?');
                Ok(Dependency { name: Name::from(bare), req: req.parse()?, optional: bare.len() < name.len() })
            })
            .collect::<Result<_, ParseError>>()?;
        self.packages.entry(name.into()).or_default().push(Release { version, deps, yanked });
        Ok(())
    }
}

impl Source for Registry {
    fn releases(&self, name: &str) -> Option<&[Release]> {
        self.packages.get(name).map(Vec::as_slice)
    }
}

struct Counting<S> {
    inner: S,
    requests: Cell<usize>,
}

impl<S: Source> Source for Counting<S> {
    fn releases(&self, name: &str) -> Option<&[Release]> {
        self.requests.set(self.requests.get() + 1);
        self.inner.releases(name)
    }
}

// ---------------------------------------------------------------------------
// Resolution
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Demand {
    by: String,
    req: Requirement,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    Unknown { name: Name, by: String },
    Conflict { name: Name, demands: Vec<(String, String)> },
    TooHard(usize),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { name, by } => write!(f, "{by} needs {name}, which does not exist"),
            Self::Conflict { name, demands } => {
                write!(f, "no version of {name} satisfies")?;
                demands.iter().try_for_each(|(by, req)| write!(f, "\n  {req:<16} (from {by})"))
            }
            Self::TooHard(n) => write!(f, "gave up after {n} steps"),
        }
    }
}

impl std::error::Error for ResolveError {}

type Selection = BTreeMap<Name, Version>;

struct Resolver<'a, S: Source + ?Sized> {
    source: &'a S,
    selected: Selection,
    demands: BTreeMap<Name, Vec<Demand>>,
    steps: usize,
    max_steps: usize,
    locked: Option<&'a Selection>,
}

impl<'a, S: Source + ?Sized> Resolver<'a, S> {
    fn new(source: &'a S) -> Self {
        Resolver {
            source,
            selected: BTreeMap::new(),
            demands: BTreeMap::new(),
            steps: 0,
            max_steps: 100_000,
            locked: None,
        }
    }

    fn with_lock(mut self, lock: &'a Selection) -> Self {
        self.locked = Some(lock);
        self
    }

    fn resolve(mut self, roots: &[(&str, &str)]) -> Result<Resolution, Box<dyn std::error::Error>> {
        for (name, req) in roots {
            let demand = Demand { by: "the project".to_owned(), req: req.parse()? };
            self.demands.entry(Name::from(*name)).or_default().push(demand);
        }
        self.search()?;
        Ok(Resolution { selected: self.selected, steps: self.steps })
    }

    fn candidates(&self, name: &Name) -> Result<Vec<&'a Release>, ResolveError> {
        let demands = &self.demands[name];
        let source: &'a S = self.source;
        let releases = source.releases(name).ok_or_else(|| ResolveError::Unknown {
            name: name.clone(),
            by: demands.first().map(|d| d.by.clone()).unwrap_or_default(),
        })?;
        let locked = self.locked.and_then(|l| l.get(name));
        let mut found: Vec<&Release> = releases
            .iter()
            .filter(|r| !r.yanked || locked == Some(&r.version))
            .filter(|r| demands.iter().all(|d| d.req.matches(&r.version)))
            .collect();
        found.sort_by_key(|r| Reverse(locked == Some(&r.version)));
        if found.is_empty() {
            let demands = demands.iter().map(|d| (d.by.clone(), d.req.to_string())).collect();
            return Err(ResolveError::Conflict { name: name.clone(), demands });
        }
        Ok(found)
    }

    /// Chooses the open package with the fewest candidates first.
    fn search(&mut self) -> Result<(), ResolveError> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(ResolveError::TooHard(self.max_steps));
        }
        let mut best: Option<(Name, Vec<&'a Release>)> = None;
        for name in self.demands.keys().filter(|n| !self.selected.contains_key(*n)) {
            let c = self.candidates(name)?;
            if best.as_ref().is_none_or(|(_, b)| c.len() < b.len()) {
                best = Some((name.clone(), c));
            }
        }
        let Some((name, candidates)) = best else { return Ok(()) };
        let mut first_error = None;
        for release in candidates {
            let by = format!("{name} {}", release.version);
            if let Some(e) = self.clash(release, &by) {
                first_error.get_or_insert(e);
                continue;
            }
            let needed: Vec<&Dependency> = release.deps.iter().filter(|d| !d.optional).collect();
            for d in &needed {
                self.demands.entry(d.name.clone()).or_default().push(Demand { by: by.clone(), req: d.req.clone() });
            }
            self.selected.insert(name.clone(), release.version.clone());
            match self.search() {
                Ok(()) => return Ok(()),
                Err(e @ ResolveError::TooHard(_)) => return Err(e),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
            self.selected.remove(&name);
            for d in needed.iter().rev() {
                if let Entry::Occupied(mut slot) = self.demands.entry(d.name.clone()) {
                    slot.get_mut().pop();
                    if slot.get().is_empty() {
                        slot.remove();
                    }
                }
            }
        }
        Err(first_error.expect("there was at least one candidate"))
    }

    fn clash(&self, release: &Release, by: &str) -> Option<ResolveError> {
        release.deps.iter().filter(|d| !d.optional).find_map(|d| {
            let chosen = self.selected.get(&d.name)?;
            if d.req.matches(chosen) {
                return None;
            }
            let mut demands: Vec<(String, String)> =
                self.demands[&d.name].iter().map(|d| (d.by.clone(), d.req.to_string())).collect();
            demands.push((by.to_string(), d.req.to_string()));
            Some(ResolveError::Conflict { name: d.name.clone(), demands })
        })
    }
}

#[derive(Debug)]
struct Resolution {
    selected: Selection,
    steps: usize,
}

impl Resolution {
    fn lock_file(&self) -> String {
        self.selected.iter().map(|(n, v)| format!("{n} = \"{v}\"\n")).collect()
    }

    fn read_lock(text: &str) -> Result<Selection, ParseError> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let (name, version) = l.split_once(" = ").ok_or(ParseError::Missing("'='"))?;
                Ok((Name::from(name), version.trim_matches('"').parse()?))
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Graph
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Package {
    name: Name,
    version: Version,
    deps: RefCell<Vec<Rc<Package>>>,
    users: RefCell<Vec<Weak<Package>>>,
}

struct Graph {
    nodes: BTreeMap<Name, Rc<Package>>,
}

impl Graph {
    fn build<S: Source>(source: &S, r: &Resolution) -> Graph {
        let nodes: BTreeMap<Name, Rc<Package>> = r
            .selected
            .iter()
            .map(|(name, version)| {
                let p = Package {
                    name: name.clone(),
                    version: version.clone(),
                    deps: RefCell::new(vec![]),
                    users: RefCell::new(vec![]),
                };
                (name.clone(), Rc::new(p))
            })
            .collect();
        for p in nodes.values() {
            let release = source.releases(&p.name).into_iter().flatten().find(|r| r.version == p.version);
            for d in release.map_or(&[][..], |r| &r.deps) {
                // Optional dependencies only order packages that are there anyway.
                if let Some(target) = nodes.get(&d.name) {
                    p.deps.borrow_mut().push(Rc::clone(target));
                    target.users.borrow_mut().push(Rc::downgrade(p));
                }
            }
        }
        Graph { nodes }
    }

    /// Dependencies first; among those that are ready, by name. A cycle is returned as an error.
    fn install_order(&self) -> Result<Vec<Rc<Package>>, Vec<Name>> {
        let mut open: BTreeMap<&str, usize> =
            self.nodes.iter().map(|(n, p)| (n.as_ref(), p.deps.borrow().len())).collect();
        let mut ready: BinaryHeap<Reverse<&str>> =
            open.iter().filter(|(_, n)| **n == 0).map(|(name, _)| Reverse(*name)).collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(Reverse(name)) = ready.pop() {
            let p = &self.nodes[name];
            open.remove(name);
            for user in p.users.borrow().iter().filter_map(Weak::upgrade) {
                let (key, _) = self.nodes.get_key_value(&user.name).expect("users are nodes");
                if let Some(n) = open.get_mut(key.as_str()) {
                    *n -= 1;
                    if *n == 0 {
                        ready.push(Reverse(key));
                    }
                }
            }
            order.push(Rc::clone(p));
        }
        if open.is_empty() { Ok(order) } else { Err(open.into_keys().map(Name::from).collect()) }
    }

    fn tree(&self, root: &str) -> String {
        fn walk(p: &Rc<Package>, prefix: &str, seen: &mut BTreeSet<Name>, out: &mut String) {
            let deps = p.deps.borrow();
            let last = deps.len().saturating_sub(1);
            for (i, d) in deps.iter().enumerate() {
                let (branch, below) = if i == last { ("└── ", "    ") } else { ("├── ", "│   ") };
                let again = !seen.insert(d.name.clone()) && !d.deps.borrow().is_empty();
                *out += &format!("{prefix}{branch}{} {}{}\n", d.name, d.version, if again { " (*)" } else { "" });
                if !again {
                    walk(d, &format!("{prefix}{below}"), seen, out);
                }
            }
        }
        let Some(p) = self.nodes.get(root) else { return format!("{root} is not installed\n") };
        let mut out = format!("{} {}\n", p.name, p.version);
        walk(p, "", &mut BTreeSet::new(), &mut out);
        out
    }

    fn unused_references(&self) -> usize {
        self.nodes.values().filter(|p| Rc::strong_count(p) == 1 && Rc::weak_count(p) == 0).count()
    }
}

// ---------------------------------------------------------------------------

const PACKAGES: &str = "\
web 2.0.0 : http ^1.2; json ^2; log ~0.4.1
web 1.5.0 : http ^1.0; json ^1
http 1.3.0 : bytes ^1; log ^0.4
http 1.2.5 yanked : bytes ^1
http 1.2.0 : bytes >=0.9, <2
http 1.0.0 :
json 2.1.0 : bytes ^2       # needs the new bytes
json 2.0.3 : bytes ^1.1
json 1.9.9 :
bytes 2.0.0 :
bytes 1.4.0 :
bytes 1.1.0 :
log 0.4.9-beta.2 : color? *
log 0.4.8 : color? ^3
log 0.3.0 :
color 3.1.0 : term ^1
term 1.0.0 : color ^3
cli 1.0.0 : color ^3.1; log ^0.4
old 1.0.0 : json ^1; web ^2
lost 1.0.0 : ghost ^1
";

fn generated(n: u64) -> String {
    let mut text = String::new();
    for i in 0..n {
        for v in 0..6u64 {
            let deps: Vec<String> = (1..=3)
                .filter(|k| i + k * 2 < n)
                .map(|k| format!("p{} ^1.{}", i + k * 2, (v * k + i) % 5))
                .collect();
            text += &format!("p{i} 1.{v}.{} : {}\n", (i * v) % 4, deps.join("; "));
        }
    }
    text
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scale = match std::env::args().nth(1) {
        Some(a) => a.parse()?,
        None => 12,
    };
    let mut versions = ["1.0.0", "1.0.0-rc.1", "1.0.0-alpha", "0.9.12", "1.0.0-alpha.2", "1.0.0-2", "1.0.10", "1.0.9+b7"]
        .iter()
        .map(|v| v.parse::<Version>())
        .collect::<Result<Vec<_>, _>>()?;
    versions.sort();
    println!("{}", versions.iter().map(ToString::to_string).collect::<Vec<_>>().join(" < "));

    for (req, v) in [("^0.2.3", "0.2.9"), ("^0.2.3", "0.3.0"), ("~1.2", "1.2.99"), (">=1, <1.5", "1.5.0"), ("=1.2", "1.2.7"), ("^1.0.0-beta", "1.0.0-rc")] {
        let r: Requirement = req.parse()?;
        println!("[{r:>18}] {} {v}", if r.matches(&v.parse()?) { "allows" } else { "rejects" });
    }
    for bad in ["1.2", "1.2.x", "1.2.3-", "1.2.99999999999999999999"] {
        if let Err(e) = bad.parse::<Version>() {
            println!("{bad}: {e}");
        }
    }
    println!("{}", "web one".parse::<Requirement>().unwrap_err());

    let registry = Counting { inner: Registry::parse(PACKAGES)?, requests: Cell::new(0) };
    for roots in [
        &[("web", "*"), ("cli", "1")][..],
        &[("web", "^1")],
        &[("old", "*")],
        &[("lost", "*")],
        &[("log", ">=0.4.9-beta"), ("bytes", "1")],
        &[("nothing", "*")],
        &[("http", "=1.2.5")],
    ] {
        println!("resolve {roots:?}");
        match Resolver::new(&registry).resolve(roots) {
            Ok(r) => print!("{}", r.lock_file()),
            Err(e) => println!("error: {e}"),
        }
    }
    println!("{} requests", registry.requests.get());

    let r = Resolver::new(&registry).resolve(&[("web", "2"), ("cli", "*")])?;
    let graph = Graph::build(&registry, &r);
    print!("{}{}{}", graph.tree("web"), graph.tree("cli"), graph.tree("ghost"));
    match graph.install_order() {
        Ok(order) => println!("install {:?}", order.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()),
        Err(cycle) => println!("cycle among {}", cycle.join(", ")),
    }
    let r = Resolver::new(&registry).resolve(&[("web", "2")])?;
    let graph = Graph::build(&registry, &r);
    if let Ok(order) = graph.install_order() {
        println!("install {:?}, {} lonely", order.iter().map(|p| &*p.name).collect::<Vec<_>>(), graph.unused_references());
    }
    let lock = Resolution::read_lock("http = \"1.2.5\"\nbytes = \"1.1.0\"\n")?;
    print!("{}", Resolver::new(&registry).with_lock(&lock).resolve(&[("web", "2")])?.lock_file());

    let big = Registry::parse(&generated(scale))?;
    let r = Resolver::new(&big).resolve(&[("p0", "*"), ("p1", "^1.2")])?;
    let sum: u64 = r.selected.values().map(|v| v.minor * 10 + v.patch).sum();
    println!("{} packages in {} steps, checksum {sum}", r.selected.len(), r.steps);
    if let Err(e) = Registry::parse("a 1.0.0 : b\n").and(Registry::parse("a 1.0.0\n\nb 1.z.0")) {
        println!("{e}; caused by {:?}", std::error::Error::source(&e).map(|s| s.to_string()));
    }
    let e = Registry::parse("a 1.0.0\n\nb 1.z.0").unwrap_err();
    println!("{e}; caused by {:?}", std::error::Error::source(&e).map(|s| s.to_string()));
    Ok(())
}

fn v(s: &str) -> Version {
    s.parse().unwrap()
}

#[test]
fn version_order() {
    assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1"));
    assert!(v("1.0.0-9") < v("1.0.0-a"));
    assert!(v("1.0.0-rc") < v("1.0.0"));
    assert_eq!(v("1.0.0+a"), v("1.0.0+b"));
    assert_eq!(v("1.2.3-x.7+q").to_string(), "1.2.3-x.7+q");
}

#[test]
fn requirements() {
    let ok = |r: &str, s: &str| r.parse::<Requirement>().unwrap().matches(&v(s));
    assert!(ok("0.0.3", "0.0.3") && !ok("0.0.3", "0.0.4"));
    assert!(ok("~1", "1.9.0") && !ok("~1.8", "1.9.0"));
    assert!(!ok("*", "1.0.0-a") && ok(">1.0.0-0", "1.0.0-a"));
}

#[test]
fn backtracks_to_older_json() {
    let registry = Registry::parse(PACKAGES).unwrap();
    let r = Resolver::new(&registry).resolve(&[("web", "2")]).unwrap();
    assert_eq!(r.selected["json"], v("2.0.3"));
    assert_eq!(r.selected.len(), 5);
}

#[test]
fn conflict_names_both_sides() {
    let registry = Registry::parse(PACKAGES).unwrap();
    let e = Resolver::new(&registry).resolve(&[("old", "*")]).unwrap_err();
    let text = e.to_string();
    assert!(text.contains("old 1.0.0") && text.contains("web 2.0.0"), "{text}");
}

#[test]
fn finds_cycles() {
    let registry = Registry::parse(PACKAGES).unwrap();
    let r = Resolver::new(&registry).resolve(&[("cli", "1")]).unwrap();
    let g = Graph::build(&registry, &r);
    let cycle = g.install_order().err().unwrap();
    assert!(cycle.iter().any(|n| &**n == "term"));
    assert!(registry.exists("cli") && !registry.exists("clip"));
}

#[test]
fn step_limit() {
    let registry = Registry::parse(PACKAGES).unwrap();
    let mut r = Resolver::new(&registry);
    r.max_steps = 1;
    let e = r.resolve(&[("web", "2")]).unwrap_err();
    assert_eq!(e.to_string(), ResolveError::TooHard(1).to_string());
}
