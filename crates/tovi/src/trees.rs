//! Random programs of many modules, and random edits of them. The names are few, so that they hide each other,
//! come from several sides and mean something else after an edit. `tovi_fuzz` uses this too.
use std::fmt::Write;

/// A number below the one given.
pub type Rnd<'r> = &'r mut dyn FnMut(usize) -> usize;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Fn, Generic, Fixed, Number, Size, Type, Alias, Choice, Shape, Trait, Module, Block, All }
use Kind::*;
#[derive(Clone)]
struct Part { kind: Kind, vis: &'static str, name: &'static str, text: String, is_use: bool }
#[derive(Clone)]
struct Mod { name: &'static str, up: usize, vis: &'static str, parts: Vec<Part>, gone: bool, /** 0: where it is declared, 1: in `name.rs`, 2: in `name/mod.rs`. */ place: usize }
#[derive(Clone)]
pub struct Tree { mods: Vec<Mod>, main: String }

/// `#1` is the path of the module around, and `#2` that of the one around that.
const VIS: [&str; 10] = ["pub ", "pub ", "pub ", "pub ", "", "", "pub(crate) ", "pub(super) ", "pub(in #1) ", "pub(in #2) "];
fn names(k: Kind) -> &'static [&'static str] {
    match k {
        // Many are names of types and of values, which are not the same thing.
        Fn => &["f", "g", "h", "T", "P", "a"], Generic => &["any", "f", "Q"], Fixed => &["fixed", "g", "S"], Number => &["K", "J", "P", "T"], Size => &["N", "J", "Q"], Type => &["S", "T", "P"], Alias => &["A", "T", "K"],
        Choice => &["E", "S"], Shape => &["H", "E", "T"], Trait => &["P", "Q", "R", "S"], Module => &["a", "b", "c", "d", "f", "T"], Block | All => &[""],
    }
}
const VARIANTS: [&str; 2] = ["V", "P"];
const KINDS: [Kind; 15] = [Fn, Fn, Generic, Fixed, Number, Size, Type, Type, Alias, Choice, Shape, Trait, Block, Block, Block];

fn pick<T: Copy>(r: Rnd, l: &[T]) -> T { l[r(l.len())] }

impl Tree {
    /// A program without errors, as far as `right` can tell.
    pub fn new(r: Rnd, size: usize, right: &mut dyn FnMut(&str) -> bool) -> Tree {
        let module = |name, up| Mod { name, up, vis: "pub ", parts: vec![], gone: false, place: 0 };
        // Without modules, a file has no table of names.
        let flat = r(4) == 0;
        let mut t = Tree { mods: vec![Mod { vis: "", ..module("", 0) }, module("a", 0), module("b", 0), module("c", 1)], main: "0i32".into() };
        if flat { t.mods.truncate(1) }
        // What most others need, in any of the modules.
        for (kind, name) in [(Type, "S"), (Type, "T"), (Trait, "P"), (Trait, "Q"), (Number, "K"), (Size, "N"), (Alias, "A"), (Shape, "H"), (Block, ""), (Block, ""), (Block, ""), (Block, "")] {
            for _ in 0..20 {
                let (old, m) = (t.clone(), r(t.mods.len()));
                let text = t.item(r, m, kind, name);
                t.mods[m].parts.push(Part { kind, vis: "pub ", name, text, is_use: false });
                if right(&t.text()) { break }
                t = old;
            }
        }
        let (mut some, mut tries) = (0, 0);
        while some < size && tries < 8 * size {
            let old = t.clone();
            tries += 1;
            if r(2) == 0 { t.longer(r) } else if !flat && r(9) == 0 && t.mods.len() < 9 { t.add_module(r) } else if r(4) == 0 { t.add_use(r) } else { t.add(r) }
            if right(&t.text()) { some += 1 } else { t = old }
        }
        t
    }
    /// Another version, and what was done.
    pub fn edit(&mut self, r: Rnd) -> String {
        let m = self.any(r);
        let n = self.mods[m].parts.len();
        let at = |t: &Tree, what: &str| format!("{what} in {}; ", t.whole(m));
        match r(18) {
            0..=2 => { self.add(r); "new item; ".into() }
            3 | 4 => { self.add_use(r); "new use; ".into() }
            5 if self.mods.len() < 14 => { self.add_module(r); "new module; ".into() }
            6 if m > 0 => { let s = at(self, "module gone"); self.remove(m); s }
            7 if m > 0 => { let s = at(self, "module renamed"); self.mods[m].name = pick(r, names(Module)); s }
            8 if m > 0 => { self.mods[m].vis = pick(r, &VIS); at(self, "module seen elsewhere") }
            9 | 10 if n > 0 => { let i = r(n); self.mods[m].parts.remove(i); at(self, "item gone") }
            11 if n > 0 => { let i = r(n); self.mods[m].parts[i].vis = pick(r, &VIS); at(self, "item seen elsewhere") }
            12 if n > 0 => { let i = r(n); let p = self.mods[m].parts.remove(i); let to = self.any(r); self.mods[to].parts.push(p); at(self, "item moved away") }
            13 if n > 1 => { let (i, j) = (r(n), r(n)); self.mods[m].parts.swap(i, j); at(self, "items change places") }
            14 if n > 0 => {
                let i = r(n);
                let (kind, name) = (self.mods[m].parts[i].kind, self.mods[m].parts[i].name);
                if !self.mods[m].parts[i].is_use { self.mods[m].parts[i].text = self.item(r, m, kind, name) }
                at(self, "item written again")
            }
            15 | 16 => { self.longer(r); "one more term; ".into() }
            _ => { self.main = self.sum(r, 0); "other `main`; ".into() }
        }
    }
    /// All in one file.
    pub fn text(&self) -> String { self.whole_text(&mut None) }
    /// The first file, and the path and text of the others.
    pub fn files(&self) -> (String, Vec<(String, String)>) {
        let mut files = Some(vec![]);
        (self.whole_text(&mut files), files.unwrap())
    }
    /// Give some of the modules another place. This does not change the program.
    pub fn place(&mut self, r: Rnd, all: bool) {
        let one = r(self.mods.len());
        for m in 1..self.mods.len() { if all || m == one { self.mods[m].place = r(3) } }
    }
    /// Two modules with one name in the same place would have one file.
    #[allow(dead_code)] // `tovi_fuzz` asks rustc instead.
    pub fn doubles(&self) -> bool {
        let all: Vec<_> = self.mods.iter().skip(1).filter(|m| !m.gone).map(|m| (m.up, m.name)).collect();
        all.iter().enumerate().any(|(i, m)| all[..i].contains(m))
    }
    fn whole_text(&self, files: &mut Option<Vec<(String, String)>>) -> String {
        let mut out = String::new();
        self.write(0, 0, &mut out, "", files);
        write!(out, "fn main() {{\n    let n = 3;\n    println!(\"{{}}\", {});\n}}\n#[test]\nfn works() {{ let n = 1; assert_eq!({}, 7); }}\n", self.main, self.main).unwrap();
        out
    }
    fn write(&self, m: usize, deep: usize, out: &mut String, folder: &str, files: &mut Option<Vec<(String, String)>>) {
        let tab = "    ".repeat(deep);
        for p in &self.mods[m].parts {
            let derive = match p.kind { _ if p.is_use => "", Type | Shape => "#[derive(Clone, Copy)] ", Choice => "#[derive(Clone, Copy)] #[repr(i32)] ", _ => "" };
            writeln!(out, "{tab}{derive}{}{}", self.seen(m, if p.kind == Block { "" } else { p.vis }), self.seen(m, &p.text)).unwrap();
        }
        for (i, s) in self.mods.iter().enumerate().skip(1).filter(|s| !s.1.gone && s.1.up == m) {
            let inside = format!("{folder}{}/", s.name);
            if s.place > 0 && files.is_some() {
                writeln!(out, "{tab}{}mod {};", self.seen(m, s.vis), s.name).unwrap();
                let mut text = String::new();
                self.write(i, 0, &mut text, &inside, files);
                files.as_mut().unwrap().push((if s.place == 1 { format!("{folder}{}.rs", s.name) } else { inside + "mod.rs" }, text));
                continue
            }
            writeln!(out, "{tab}{}mod {} {{", self.seen(m, s.vis), s.name).unwrap();
            self.write(i, deep + 1, out, &inside, files);
            writeln!(out, "{tab}}}").unwrap();
        }
    }
    /// With the paths of the modules that `VIS` means in `m`.
    fn seen(&self, m: usize, text: &str) -> String {
        let up = self.mods[m].up;
        if !text.contains('#') { text.into() } else { text.replace("#1", &self.whole(up)).replace("#2", &self.whole(self.mods[up].up)) }
    }
    fn any(&self, r: Rnd) -> usize { loop { let m = r(self.mods.len()); if !self.mods[m].gone { return m } } }
    fn remove(&mut self, m: usize) {
        self.mods[m].gone = true;
        for i in 1..self.mods.len() { if !self.mods[i].gone && self.mods[i].up == m { self.remove(i) } }
    }
    fn add_module(&mut self, r: Rnd) {
        let up = self.any(r);
        let m = Mod { name: pick(r, names(Module)), up, vis: pick(r, &VIS), parts: vec![], gone: false, place: 0 };
        // One name for two modules says nothing new.
        if !self.mods.iter().any(|o| !o.gone && o.up == up && o.name == m.name) { self.mods.push(m) }
    }
    fn add(&mut self, r: Rnd) {
        let (m, kind) = (self.any(r), pick(r, &KINDS));
        let name = pick(r, names(kind));
        let text = self.item(r, m, kind, name);
        let vis = pick(r, &VIS);
        let at = r(self.mods[m].parts.len() + 1);
        self.mods[m].parts.insert(at, Part { kind, vis, name, text, is_use: false });
    }
    /// One more term in some sum.
    fn longer(&mut self, r: Rnd) {
        let sums: Vec<(usize, usize)> = self.mods.iter().enumerate().filter(|m| !m.1.gone).flat_map(|(m, of)| of.parts.iter().enumerate().filter(|p| p.1.text.contains("0i32")).map(move |p| (m, p.0))).collect();
        if sums.is_empty() || r(5) == 0 { let t = self.term(r, 0); self.main = self.main.replacen("0i32", &format!("0i32.wrapping_add({t})"), 1); return }
        let (m, i) = pick(r, &sums);
        let t = self.term(r, m);
        let text = &mut self.mods[m].parts[i].text;
        *text = text.replacen("0i32", &format!("0i32.wrapping_add({t})"), 1);
    }
    fn add_use(&mut self, r: Rnd) {
        let m = self.any(r);
        let vis = pick(r, &["", "", "pub ", "pub(crate) ", "pub(in #1) "]);
        let part = if r(3) == 0 {
            let of = self.any(r);
            Part { kind: All, vis, name: "", text: format!("use {}*;", self.around(r, m, of)), is_use: true }
        } else if r(8) == 0 {
            // It may come from a `*`, or from several.
            let kind = pick(r, &[Fn, Type, Trait, Size, Module]);
            let name = pick(r, names(kind));
            Part { kind, vis, name, text: format!("use self::{name};"), is_use: true }
        } else {
            let kind = pick(r, &[Fn, Generic, Fixed, Number, Size, Type, Choice, Shape, Trait, Trait, Module]);
            let Some((path, name)) = self.find(r, m, kind) else { return };
            // Alone, its own name is no path in a `use`.
            let path = if path.contains("::") { path } else { format!("self::{path}") };
            let (name, text) = match r(5) { 0 => { let n = pick(r, names(kind)); (n, format!("use {path} as {n};")) } 1 if kind == Trait => ("", format!("use {path} as _;")), 2 if kind == Trait => ("", format!("use {path}::{{}};")), _ => (name, format!("use {path};")) };
            Part { kind, vis, name, text, is_use: true }
        };
        self.mods[m].parts.push(part);
    }
    /// The path of a module from the root on.
    fn whole(&self, m: usize) -> String { if m == 0 { "crate".into() } else { format!("{}::{}", self.whole(self.mods[m].up), self.mods[m].name) } }
    /// What to write in `from` before the name of something in `to`.
    fn around(&self, r: Rnd, from: usize, to: usize) -> String {
        if from == to { return "self::".into() }
        if to != 0 && self.mods[to].up == from && r(2) == 0 { return format!("{}::", self.mods[to].name) }
        if r(2) == 0 {
            let (mut at, mut ups) = (from, String::new());
            while at != 0 {
                at = self.mods[at].up;
                ups += "super::";
                if at == to { return ups }
                if to != 0 && self.mods[to].up == at { return format!("{ups}{}::", self.mods[to].name) }
            }
        }
        format!("{}::", self.whole(to))
    }
    /// How `from` can write something of this kind, if there is one, and its name.
    fn find(&self, r: Rnd, from: usize, kind: Kind) -> Option<(String, &'static str)> {
        if kind == Module {
            let m = self.any(r);
            return (m > 0).then(|| (format!("{}{}", self.around(r, from, self.mods[m].up), self.mods[m].name), self.mods[m].name));
        }
        let all: Vec<(usize, &'static str)> = self.mods.iter().enumerate().filter(|m| !m.1.gone).flat_map(|(i, m)| m.parts.iter().filter(|p| p.kind == kind && !p.name.is_empty()).map(move |p| (i, p.name))).collect();
        if all.is_empty() { return None }
        // What stands near, more often.
        let near = all.iter().copied().filter(|a| a.0 == from).collect::<Vec<_>>();
        let (m, name) = if !near.is_empty() && r(2) == 0 { pick(r, &near) } else { pick(r, &all) };
        let bare = m == from || self.mods[from].parts.iter().any(|p| p.kind == All);
        Some((if bare && r(4) > 0 { name.into() } else { format!("{}{name}", self.around(r, from, m)) }, name))
    }
    fn path(&self, r: Rnd, from: usize, kind: Kind) -> Option<String> { self.find(r, from, kind).map(|p| p.0) }
    /// A number that is known when the program is compiled.
    fn fixed(&self, r: Rnd, m: usize, deeper: Option<&str>) -> String {
        let kind = pick(r, &[Number, Number, Fixed, Choice, Size, Block]);
        let Some(path) = self.path(r, m, kind) else { return (r(9) + 1).to_string() };
        match kind { Number => format!("{path} % 50 + {}", r(9)), Fixed => format!("{path}({})", deeper.map_or(r(4).to_string(), String::from)), Choice => format!("{path}::X as i32 + {}", r(4)), _ => format!("{path} as i32 + {}", r(4)) }
    }
    /// The length of an array.
    fn length(&self, r: Rnd, m: usize) -> Option<String> {
        Some(match r(6) {
            0 => format!("{}::L", self.path(r, m, Type)?),
            1 => format!("if 1 < {} {{ 2 }} else {{ 1 }}", self.path(r, m, Size)?),
            2 => format!("self::{}", pick(r, names(Size))),
            _ => self.path(r, m, Size)?,
        })
    }
    /// The text of an item without what stands before it.
    fn item(&self, r: Rnd, m: usize, kind: Kind, name: &str) -> String {
        match kind {
            Fn => format!("fn {name}(n: i32) -> i32 {{ if n <= 0 {{ return {}; }} {} }}", r(9), self.sum(r, m)),
            Generic => format!("fn {name}<X>(_: X, n: i32) -> i32 {{ if n <= 0 {{ return {}; }} {} }}", r(9), self.sum(r, m)),
            Fixed => format!("const fn {name}(n: i32) -> i32 {{ if n <= 0 {{ {} }} else {{ {} }} }}", r(9), self.fixed(r, m, Some("n - 1"))),
            Number => format!("const {name}: i32 = {};", self.fixed(r, m, None)),
            Size => { let of = self.path(r, m, Size); match of { Some(p) if r(2) == 0 => format!("const {name}: usize = {p} % 5 + {};", r(3) + 1), _ => format!("const {name}: usize = ({}) as usize % 7 + 1;", self.fixed(r, m, None)) } }
            Type => format!("struct {name}({}i32);", pick(r, &["pub ", "pub ", "pub ", "", "pub(crate) ", "pub(super) ", "pub(in #1) ", "pub(in #2) "])),
            Alias if r(5) == 0 && let Some(l) = self.length(r, m) => format!("type {name} = [i32; {l}];"),
            Alias => format!("type {name} = {};", self.path(r, m, Type).unwrap_or("i32".into())),
            Choice => format!("enum {name} {{ X = {}, Y }}", self.fixed(r, m, None)),
            // Variants of every form, some with names that other things have too.
            Shape => format!("enum {name} {{ {} {{ n: i32, k: i32 }}, {}(i32), Z }}", VARIANTS[0], VARIANTS[1]),
            Trait => format!("trait {name} {{ fn {}(&self, n: i32) -> i32 {{ if n <= 0 {{ return {}; }} {} }} }}", pick(r, &["p", "q"]), r(9), self.sum(r, m)),
            _ => {
                let kind = pick(r, &[Type, Type, Type, Alias, Size]);
                if kind == Type && r(4) == 0 && let Some(p) = self.path(r, m, Type) { return format!("impl {p} {{ {}const L: usize = {}; }}", pick(r, &VIS), r(3) + 1) }
                let this = if kind == Size { self.length(r, m).map(|l| format!("[i32; {l}]")) } else { self.path(r, m, kind) }.unwrap_or("i32".into());
                let f = format!("fn {}(&self, n: i32) -> i32 {{ if n <= 0 {{ return {}; }} {} }}", pick(r, &["p", "q"]), r(9), self.sum(r, m));
                match self.path(r, m, Trait) { Some(t) if r(3) > 0 => format!("impl {t} for {this} {{ {} }}", if r(2) == 0 { &f } else { "" }), _ => format!("impl {this} {{ {}{f} }}", pick(r, &VIS)) }
            }
        }
    }
    fn sum(&self, r: Rnd, m: usize) -> String {
        let mut out = "0i32".to_string();
        for _ in 0..1 + r(3) / 2 { let t = self.term(r, m); write!(out, ".wrapping_add({t})").unwrap() }
        out
    }
    fn term(&self, r: Rnd, m: usize) -> String { (0..6).find_map(|_| self.term_of(r, m)).unwrap_or_else(|| format!("n + {}", r(9))) }
    fn term_of(&self, r: Rnd, m: usize) -> Option<String> {
        let method = pick(r, &["p", "q"]);
        Some(match r(28) {
            0 => format!("{}(n - 1)", self.path(r, m, Fn)?),
            1 => format!("{}('x', n - 1)", self.path(r, m, Generic)?),
            2 => self.fixed(r, m, None),
            3 | 4 | 13..=15 => format!("{}(n).{method}(n - 1)", self.path(r, m, Type)?),
            5 => format!("{{ use {}; {}(4).{method}(n - 1) }}", self.path(r, m, Trait)?, self.path(r, m, Type)?),
            6 => { let of = self.any(r); format!("{{ use {}*; {}(4).{method}(n - 1) }}", self.around(r, m, of), self.path(r, m, Type)?) }
            7 => { let of = self.any(r); format!("{{ use {}*; {}(n - 1) }}", self.around(r, m, of), pick(r, names(Fn))) }
            8 => format!("{}::{method}(&{}(2), n - 1)", self.path(r, m, Trait)?, self.path(r, m, Type)?),
            9 => format!("(|x: {}| x.{method}(n - 1))({}(1))", self.path(r, m, Alias)?, self.path(r, m, Type)?),
            10 => format!("[1i32; {}].{method}(n - 1)", self.path(r, m, Size)?),
            11 => format!("{}(5).0", self.path(r, m, Type)?),
            25 => format!("{{ let x: [i32; {}] = [n; _]; x.{method}(n - 1) }}", self.length(r, m)?),
            26 => {
                let (one, two, name) = (self.any(r), self.any(r), pick(r, names(Fn)));
                let own = pick(r, &["use ", "use self::", ""]);
                let own = if own.is_empty() { String::new() } else { format!("{own}{name}; ") };
                format!("{{ use {}*; {own}use {}*; {name}(n - 1) }}", self.around(r, m, one), self.around(r, m, two))
            }
            // Items in a block hide what a `*` brings there, but only as what they are.
            16 => { let (of, name) = (self.any(r), pick(r, names(Fn))); format!("{{ use {}*; fn {name}(n: i32) -> i32 {{ n + {} }} {name}(n - 1) }}", self.around(r, m, of), r(9)) }
            17 => { let of = self.any(r); format!("{{ use {}*; const {}: i32 = {}; {}(4).{method}(n - 1) }}", self.around(r, m, of), pick(r, names(Trait)), r(9), self.path(r, m, Type)?) }
            18 => {
                let (of, name) = (self.any(r), pick(r, names(Type)));
                format!("{{ let x = {name}(4).{method}(n - 1); use {}*; struct {name}(i32); impl {name} {{ fn {method}(&self, n: i32) -> i32 {{ self.0 + n + {} }} }} x }}", self.around(r, m, of), r(9))
            }
            19 => { let (path, name) = self.find(r, m, Trait)?; format!("{{ use {path}; fn {name}(n: i32) -> i32 {{ {}(4).{method}(n) }} {name}(n - 1) }}", self.path(r, m, Type)?) }
            // The variants of an enum, brought into a block in every way, made and taken apart.
            20..=24 => {
                let (path, name) = self.find(r, m, Shape)?;
                let [v, p] = VARIANTS;
                let (bring, v, p, z) = match r(8) {
                    0..=2 => (format!("{path}::*"), v.into(), p.into(), "Z".into()),
                    3 => (format!("{path}::{{{v}, {p}, Z}}"), v.into(), p.into(), "Z".into()),
                    4 => (format!("{path}::{{self, {v} as {p}, {p} as {v}}}"), p.into(), v.into(), format!("{name}::Z")),
                    5 => (format!("{path}::{{self as L}}"), format!("L::{v}"), format!("L::{p}"), "L::Z".into()),
                    6 if path.contains("::") => (format!("{path}::{{self}}"), format!("{name}::{v}"), format!("{name}::{p}"), format!("{name}::Z")),
                    _ => (format!("{path}::{{}}"), format!("{path}::{v}"), format!("{path}::{p}"), format!("{path}::Z")),
                };
                let made = match r(4) { 0 => format!("{v} {{ n, k: {} }}", r(9)), 1 => format!("{v} {{ k: n - 1, n: {} }}", r(9)), 2 => format!("{p}(n)"), _ => z.clone() };
                let hides = if r(4) == 0 { format!("fn {}(n: i32) -> i32 {{ n }} ", pick(r, names(Fn))) } else { String::new() };
                match r(3) {
                    0 => format!("{{ use {bring}; {hides}if let {v} {{ k, .. }} = ({made}) {{ k }} else {{ n }} }}"),
                    _ => format!("{{ use {bring}; {hides}let x = {made}; match x {{ {v} {{ n, k }} => n.wrapping_sub(k), {p}(k) => k, {z} => {} }} }}", r(9)),
                }
            }
            _ => format!("{}::{}(n - 1)", self.path(r, m, Module)?, pick(r, names(Fn))),
        })
    }
}
