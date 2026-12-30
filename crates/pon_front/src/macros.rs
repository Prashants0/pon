//! Declarative macros, and the macros of the library that know where they stand.
//!
//! The file is read as trees of tokens, where a bracket holds what is in it. A call
//! becomes other trees (`rules`), in which calls are looked for again. What comes
//! out is a list of tokens that goes into the text of the file in place of the call,
//! see `marks`. Each token knows where it was written or, if it is of a macro, the
//! call in the file that it is for.
use crate::{diag, lex::{Lexer, T}, marks::{self, Group}, modules::CRATE};
use pon_ir::Diag;
use rules::{call_at, word, Arguments, Give, Kind, Rule};
use std::{collections::HashMap, rc::Rc};
mod builtins;
mod inner;
mod several;
pub use several::{Became, Expanded, Given, Maps, expand_files};
mod rules;

/// A token, with all that is in it if it is a bracket or a group without one (`T::Open`).
#[derive(Clone)]
struct Tree {
    text: Rc<str>,
    kind: T,
    /// Nothing stands between it and the next.
    joint: bool,
    /// Something stands between a bracket and what is in it.
    wide: bool,
    from: From,
    /// For a group: the fragment that it is.
    frag: Option<Kind>,
    /// Which expansions it went through as a token of the macro: a number of `Expander::contexts`.
    context: u32,
    /// Where it was written or, with a `call`, where that stands in the file.
    at: u32,
    end: u32,
    /// The call in the file that made it, counted from 1.
    call: u32,
    kids: Rc<[Tree]>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum From { Token, /** What a `$x:ident` was. */ Name, /** `$crate` */ Dollar, /** `#[doc = ".."]` that was a comment. */ Doc }
impl Tree {
    fn new(kind: T, text: &str, at: u32) -> Tree { Tree { text: text.into(), kind, joint: false, wide: false, from: From::Token, frag: None, context: 0, at, end: at, call: 0, kids: Rc::from([]) } }
}
fn text(ts: &[Tree], i: usize) -> &str { ts.get(i).map_or("", |t| &*t.text) }

type Res<A> = Result<A, String>;

fn close(s: &str) -> &'static str { match s { "(" => ")", "[" => "]", "{" => "}", _ => "" } }

/// Some tokens as rustc shows them.
pub(crate) fn spaced(src: &str) -> String {
    let shown = trees(&mut Lexer::new(src, false), 0, "", 0, Read::All).ok().and_then(|ts| builtins::stringify(&ts).ok());
    shown.unwrap_or_else(|| src.trim().into())
}

/// Say which bracket is wrong, in the words the parser uses.
#[cold]
pub(crate) fn unbalanced(l: &Lexer, open: u32, until: &str) -> Diag {
    let found = std::str::from_utf8(&l.src[l.start as usize..l.end as usize]).unwrap_or("");
    match (l.tok, until) {
        (T::Eof, "}") => crate::scan::why_unclosed(l.src, open),
        (T::Eof, _) => diag("syntax", open, open + 1, format!("this `{}` is never closed", l.src[open as usize] as char)),
        (T::RBrace, "") => diag("unexpected-close-brace", l.start, l.end, "this `}` closes nothing".into()),
        (_, "") => diag("syntax", l.start, l.end, format!("this `{found}` closes nothing")),
        _ => diag("syntax", l.start, l.end, format!("expected `{until}`, found `{found}`")),
    }
}

/// A lexer for text as someone wrote it.
fn written(src: &str) -> Lexer<'_> { let mut l = Lexer::new(src, false); l.marked = false; l }

/// So many macros can be in each other, as for rustc.
const LIMIT: u32 = 128;
const TOO_DEEP: &str = "unsupported: macros in macros are nested too deeply";
/// What to read of a text: all, no functions without a macro, or also nothing more after some definitions if it calls none of them.
#[derive(Clone, Copy, PartialEq)]
enum Read { All, Calls, Own }
/// The tokens up to `until`, which closes the bracket at `open`.
fn trees(l: &mut Lexer, open: u32, until: &str, depth: u32, all: Read) -> Result<Vec<Tree>, Diag> {
    let mut out: Vec<Tree> = vec![];
    loop {
        l.next();
        let (start, kind) = (l.start, l.tok);
        let s = std::str::from_utf8(&l.src[start as usize..l.end as usize]).unwrap_or("");
        if kind == T::Bad { return Err(diag(l.bad.code, start, l.end, l.bad.msg.into())) }
        // rustc says so even where nothing uses it.
        if let Some(d) = crate::parse::unreadable(l) { return Err(d) }
        if s == until { return Ok(out) }
        if matches!(kind, T::Eof | T::RParen | T::RBrace | T::RBracket) { return Err(unbalanced(l, open, until)) }
        if depth > 128 { return Err(diag("too-deep", start, l.end, "this code is nested too deeply".into())) }
        if let Some(t) = out.last_mut() { t.joint = t.end == start }
        if matches!(kind, T::OuterDoc | T::InnerDoc) && depth > 0 {
            let shown = if s.starts_with("//") { &s[3..] } else { &s[3..s.len() - 2] };
            let doc = format!("#{}[doc = {shown:?}]", if kind == T::InnerDoc { "!" } else { "" });
            let mut ts = trees(&mut written(&doc), 0, "", 0, Read::All)?;
            stand_at(&mut ts, start, l.end);
            out.extend(ts);
            continue;
        }
        let mut t = Tree { at: start, end: l.end, ..Tree::new(kind, s, start) };
        // Only a body with a `!` in it can define or call a macro.
        let body = depth == 0 && all != Read::All && kind == T::LBrace && out.iter().rev().take_while(|t| !matches!(t.kind, T::Semi | T::LBrace)).any(|t| t.kind == T::Fn);
        if body && let (Some(end), _) = crate::scan::skip_body(l.src, l.pos, &mut vec![]) && !l.src[l.pos..end].contains(&b'!') {
            (l.pos, l.end) = (end, end as u32);
        } else if !close(s).is_empty() {
            let inside = l.end;
            t.kids = trees(l, start, close(s), depth + 1, all)?.into();
            t.wide = t.kids.first().is_some_and(|k| k.at != inside);
        }
        t.end = l.end;
        out.push(t);
        // Often a few definitions stand first and nothing calls them after that.
        if depth == 0 && all == Read::Own && kind == T::LBrace && out.len() == 4 && text(&out, 0) == "macro_rules" {
            let rest = std::str::from_utf8(&l.src[l.pos..]).unwrap_or("!");
            let name = text(&out, 2);
            let brought = || rest.match_indices("use").any(|(at, _)| rest[at..].split(';').next().is_some_and(|l| l.contains(name)));
            if !may_define(rest) && !brought() && !rest.match_indices('!').any(|(at, _)| rest[..at].trim_end().ends_with(name)) { return Ok(out) }
        }
    }
}

/// Note each path of a `use`, whose tokens these are.
fn unread(ts: &[Tree], before: &mut Vec<Rc<str>>, at: (u32, u32), e: &mut Expander) {
    for part in ts.split(|t| t.kind == T::Comma) {
        let known = before.len();
        for t in part.iter().take_while(|t| t.kind != T::As) {
            if !t.kids.is_empty() { unread(&t.kids, before, at, e) } else if t.kind != T::PathSep { before.push(t.text.clone()) }
        }
        if part.last().is_some_and(|t| t.kids.is_empty()) {
            let mut path = before.clone();
            if path.len() > 1 && let Some(name) = e.in_block(&path[0]) { path[0] = name }
            e.unread.push((e.module.clone(), path, at))
        }
        before.truncate(known);
    }
}

// ------------------------------------------------ What comes out

enum What { Token(T), /** The flag here and in `Close`: does the file have this place, for what begins or ends here? */ Open(Group, bool), Close(bool), /** Where the macro of this number was defined. */ Defined(u32), /** An item begins that is compiled on its own. */ Item }
struct Piece { what: What, text: Rc<str>, from: From, context: u32, at: u32, end: u32, call: u32 }
/// Tokens in place of a part of the file.
struct Edit { start: u32, end: u32, pieces: Vec<Piece>, /** Which item it is in. */ item: u32 }

struct Def { name: Rc<str>, rules: Rc<Vec<Rule>>, id: u32, /** The expansion that made it, or 0. */ within: u32, /** Only for tests. */ test: bool, exported: bool, /** From a `use` in a block: one more than the number of modules around it, else 0. */ used: usize, /** The module it was defined in, or the `use` stands in, and how many blocks are around that. */ home: Rc<str>, blocks: u32, /** How other files know it, if a macro made it; see `several`. */ abroad: Option<several::Abroad> }
impl Clone for Def { fn clone(&self) -> Def { Def { name: self.name.clone(), rules: self.rules.clone(), home: self.home.clone(), abroad: self.abroad.clone(), ..*self } } }
/// A macro that a `use` or `#[macro_export]` gave a path, and the module that may use it.
#[derive(Clone)]
struct Known { def: Def, seen_in: String }
struct Call { name: Box<str>, at: u32, end: u32 }

/// What stands between two brackets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place { Items, Statements, Other }

struct Expander<'a> {
    src: &'a str,
    file: &'a str,
    /// The first file of the program, by which that is called, and the folder of this one.
    root: &'a str,
    folder: Option<&'a std::path::Path>,
    outside: &'a Outside,
    /// See `Outside`, but for the crate of this file.
    cargo: &'a [(Box<str>, Box<str>)],
    /// All files, and the number of this one, if there are several.
    files: Option<(&'a several::Files<'a>, usize)>,
    /// What this said that is not in the files with the program.
    told: several::Told,
    /// The macros known here, the last one first.
    defs: Vec<Def>,
    /// Those that have a path from the root.
    paths: Rc<HashMap<String, Known>>,
    crates: Rc<several::Names>,
    count: u32,
    module: Vec<Rc<str>>,
    /// How many blocks are around what is read now.
    blocks: u32,
    /// The modules in each of these blocks, back to the last module: the name, and the one that it has in paths here, with a number,
    /// because it means nothing outside of the block.
    rooms: Vec<Vec<(Rc<str>, Rc<str>)>>,
    /// How many modules in blocks there were.
    inner: u32,
    /// For each module that was read: the one that may name it.
    modules: Rc<HashMap<String, String>>,
    /// What each name of a macro without a path was taken for, by module: the number of the macro, or 0 for one of Rust.
    /// A `use` or an exported macro further down may say something else.
    taken: std::cell::RefCell<HashMap<(String, Rc<str>, u32), (u32, u32)>>,
    /// The modules with a `use` that brings no macro known before it, the path there, and where that is.
    unread: Vec<(Vec<Rc<str>>, Vec<Rc<str>>, (u32, u32))>,
    /// Is this only for tests?
    testing: bool,
    calls: Vec<Call>,
    /// By number: the context before the last expansion, and that.
    contexts: Vec<(u32, u32)>,
    numbers: HashMap<(u32, u32), u32>,
    /// By number: the macro, and the expansion around it. 0 is the file.
    expansions: Vec<(u32, u32)>,
    within: u32,
    /// How many more tokens there may be.
    left: usize,
    out: Vec<Piece>,
    edits: Vec<Edit>,
    item: u32,
    /// In an attribute or `use`, which have no groups.
    attribute: bool,
    /// Can what is read now, if it is a single text, be the format string of a macro?
    first: bool,
    /// Is this what a macro gets of which the third argument is that?
    compares: bool,
    /// Is what a call became, which is read next, statements up to its end?
    whole: bool,
    /// In the body of a function or the like.
    body: bool,
    /// How many `concat!` are in each other.
    deep: u32,
    /// How many macros of rustc's own, which no call here stands for, this is in as well; and the same with all calls.
    more: u32,
    level: u32,
}

/// What macros may ask for besides the file itself.
#[derive(Clone, Default)]
pub struct Outside {
    /// The folder that the file is in, for `include_str!`.
    pub folder: Option<std::path::PathBuf>,
    /// For `env!`.
    pub variables: Variables,
    /// What cargo adds to those for the package of the program, if that has one.
    pub cargo: std::sync::Arc<[(Box<str>, Box<str>)]>,
    /// Was one asked for that is `Unknown`?
    pub asked: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
/// The variables of the environment that a program is built in.
#[derive(Clone, Default)]
pub enum Variables {
    /// Those of this process.
    #[default]
    Own,
    /// Each as `NAME=value`, with a NUL behind it.
    Given(Vec<u8>),
    /// Who knows them has not said it.
    Unknown,
}
impl Outside {
    /// Err if it has a value that is not text.
    fn variable(&self, name: &str) -> Result<Option<String>, ()> {
        // No variable has such a name.
        if name.is_empty() || name.contains(['=', '\0']) { return Ok(None) }
        match &self.variables {
            Variables::Own => match std::env::var(name) { Ok(v) => Ok(Some(v)), Err(std::env::VarError::NotPresent) => Ok(None), Err(_) => Err(()) },
            Variables::Unknown => { self.asked.store(true, std::sync::atomic::Ordering::Relaxed); Ok(None) }
            Variables::Given(all) => {
                let same = |n: &[u8]| n == name.as_bytes() || cfg!(windows) && std::str::from_utf8(n).is_ok_and(|n| same_on_windows(n, name));
                let of = |v: &[u8]| v.iter().skip(1).position(|&b| b == b'=').filter(|&i| same(&v[..i + 1])).map(|i| v[i + 2..].to_vec());
                all.split(|&b| b == 0).find_map(of).map(|v| String::from_utf8(v).map_err(|_| ())).transpose()
            }
        }
    }
}

/// Windows has a table of its own for which letters are the same in names of variables, and `Command` asks it.
fn same_on_windows(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || !(a.is_ascii() && b.is_ascii()) && std::process::Command::new("").env(a, "").env(b, "").get_envs().count() == 1
}

/// The macros that every Rust program knows.
const STANDARD: [&str; 35] = [
    "assert", "assert_eq", "assert_ne", "cfg", "column", "compile_error", "concat", "dbg", "debug_assert", "debug_assert_eq",
    "debug_assert_ne", "env", "eprint", "eprintln", "file", "format", "format_args", "include", "include_bytes", "include_str",
    "line", "matches", "module_path", "option_env", "panic", "print", "println", "stringify",
    "thread_local", "todo", "unimplemented", "unreachable", "vec", "write", "writeln",
];

/// An attribute before something: where it stands, its first word, and all of it.
struct Attribute<'t> { name: &'t str, ts: &'t [Tree] }
impl Attribute<'_> {
    fn is_test(&self) -> bool { self.name == "cfg" && self.ts.len() == 2 && matches!(&*self.ts[1].kids, [t] if &*t.text == "test") }
    /// Does it say nothing about what the program does?
    fn is_idle(&self) -> bool {
        fn write(ts: &[Tree], out: &mut String) { for t in ts { *out += &t.text; out.push(' '); write(&t.kids, out); *out += close(&t.text); } }
        let mut all = String::new();
        write(self.ts, &mut all);
        // A comment has none.
        all.is_empty() || matches!(self.name, "allow" | "warn" | "expect" | "doc" | "rustfmt" | "clippy" | "deprecated" | "must_use") && crate::item::is_harmless(&(all + "]"))
    }
    /// `#[macro_export]`. With `local_inner_macros`, calls in the macro would mean others than they say.
    fn is_export(&self) -> bool { self.name == "macro_export" && self.ts.len() == 1 }
}
/// These were made from a doc comment that stands there.
fn stand_at(ts: &mut [Tree], start: u32, end: u32) {
    for t in ts { (t.at, t.end, t.from) = (start, end, From::Doc); if let Some(kids) = std::rc::Rc::get_mut(&mut t.kids) { stand_at(kids, start, end) } }
}

/// The attributes and doc comments from `i` on, and what comes after them.
fn attributes(ts: &[Tree], mut i: usize) -> (Vec<Attribute<'_>>, usize) {
    let mut out = vec![];
    loop {
        match ts.get(i) {
            Some(t) if t.kind == T::OuterDoc => { out.push(Attribute { name: "doc", ts: &[] }); i += 1 }
            Some(t) if t.kind == T::Hash && ts.get(i + 1).is_some_and(|b| b.kind == T::LBracket) => { out.push(Attribute { name: text(&ts[i + 1].kids, 0), ts: &ts[i + 1].kids }); i += 2 }
            _ => return (out, i),
        }
    }
}

impl<'a> Expander<'a> {
    fn new(src: &'a str, file: &'a str, outside: &'a Outside) -> Self {
        Expander {
            src, file, root: file, folder: outside.folder.as_deref(), outside, cargo: &outside.cargo, files: None, told: Default::default(), defs: vec![], paths: Default::default(), crates: Default::default(), count: 0, module: vec![], blocks: 0, rooms: vec![], inner: 0, modules: Default::default(), taken: Default::default(), unread: vec![], testing: false, calls: vec![], contexts: vec![(0, 0)], numbers: HashMap::new(),
            expansions: vec![(0, 0)], within: 0, left: 250_000, out: vec![], edits: vec![], item: 0, attribute: false, first: true, compares: false, whole: false, body: false, deep: 0, more: 0, level: 0,
        }
    }
}
impl Expander<'_> {
    /// Does the last definition of this name come from an expansion which is not around this place, nor around
    /// another definition of the name? Rust expands in no order that says which of them it is then.
    fn is_ambiguous(&self, name: &str) -> bool {
        let mut all = self.defs.iter().rev().filter(|d| *d.name == *name).map(|d| d.within);
        let Some(last) = all.next().filter(|&d| d != 0) else { return false };
        let inside = |mut e: u32| loop {
            if e == several::ELSEWHERE { return false }
            if e == last { return true }
            if e == 0 { return false }
            e = self.expansions[e as usize].1;
        };
        !inside(self.within) && (STANDARD.contains(&name) || all.any(|d| !inside(d)))
    }
    /// An error about the macro `name` from `t` to `end`.
    fn wrong(&self, t: &Tree, end: u32, name: &str, m: &str) -> Diag {
        let (code, m) = match m.strip_prefix("unsupported: ") { Some(m) => ("unsupported", m), None => ("macro", m) };
        let mut m = format!("in `{name}!`: {m}");
        if t.call != 0 { let outer = &self.calls[t.call as usize - 1].name; if **outer != *name { m = format!("in `{outer}!`: {m}") } }
        diag(code, t.at, end, m)
    }
    fn push(&mut self, what: What, t: &Tree) { self.out.push(Piece { what, text: t.text.clone(), from: t.from, context: t.context, at: t.at, end: t.end, call: t.call }) }
    /// Put what was made since the last time in place of this part of the file.
    fn edit(&mut self, start: u32, end: u32) { let pieces = std::mem::take(&mut self.out); self.edits.push(Edit { start, end, pieces, item: self.item }) }

    /// All between two brackets, or what a call became. `made`: how many calls this is in, which are not in
    /// the file any more. `test`: each item gets a `#[cfg(test)]`, which stood before the call.
    fn scope(&mut self, ts: &[Tree], place: Place, made: u32, nest: u32, test: bool) -> Result<(), Diag> {
        if nest > 1024 && let Some(t) = ts.first() { return Err(diag("too-deep", t.at, t.end, "this code is nested too deeply".into())) }
        let testing = self.testing;
        let whole = std::mem::take(&mut self.whole);
        // The first word that says what item this is.
        let (mut i, mut item, mut fresh) = (0, "", true);
        while i < ts.len() {
            let t = &ts[i];
            let (attrs, next) = attributes(ts, i);
            if fresh && place != Place::Other { self.testing = testing || test }
            let own = attrs.iter().any(|a| a.is_test());
            if (own || attrs.iter().any(|a| a.name == "test")) && place != Place::Other { self.testing = true }
            // A definition, with all that is before it.
            if text(ts, next) == "macro_rules" && text(ts, next + 1) == "!" {
                i = self.define(ts, i, &attrs, next, place, made)?;
                fresh = true;
                continue;
            }
            if place != Place::Other && let Some(end) = self.import(ts, i, next, place, made)? { i = end; fresh = true; continue }
            if let Some((n, kind)) = call_at(ts, next) && self.is_ours(ts, next, n) {
                let name = ts[next + n - 3].text.clone();
                let group = &ts[next + n - 1];
                // In the middle of something it is a type, a pattern or a value.
                let place = if fresh { place } else { Place::Other };
                let refuse = |a: &Attribute| match place {
                    Place::Items => !a.is_test() && !a.is_idle(),
                    _ => !a.is_idle(),
                };
                if let Some(a) = attrs.iter().find(|a| refuse(a)) { return Err(self.wrong(t, group.end, &name, &format!("unsupported: `#[{}]` before a call of a macro", a.name))) }
                // To rustc, a call at the very end of statements is one of its own, with `;` or not.
                let kind = if whole && fresh && kind == Group::Call && next + n == ts.len() { Group::Braces } else { kind };
                if place == Place::Items && kind == Group::Call { return Err(self.wrong(&ts[next], group.end, &name, "a macro that gives items is called with braces, or with a `;` after it")) }
                self.call(ts, next, (n, kind), place, made, nest, test || own)?;
                i = next + n;
                if made == 0 { self.edit(t.at, group.end) }
                // The `;` belongs to the call.
                if kind == Group::Calls { if made > 0 { self.push(What::Token(T::Semi), &ts[i]) } i += 1 }
                (fresh, item) = (kind != Group::Call, "");
                continue;
            }
            if next > i {
                // The module gives its macros to what comes after it, which only matters here.
                let module = ts[next..].iter().find(|t| t.kind != T::Pub && t.kind != T::LParen).is_some_and(|t| &*t.text == "mod");
                if test && fresh && !own { self.test_attribute(t) }
                fresh = false;
                let mut from = i;
                while from < next {
                    let to = from + 1 + (ts[from].kind == T::Hash) as usize;
                    let name = text(&ts[to - 1].kids, 0);
                    if module && name == "macro_use" && ts[to - 1].kids.len() > 1 { return Err(diag("macro", ts[from].at, ts[to - 1].end, "`#[macro_use]` before a module has no arguments".into())) }
                    if module && name == "macro_use" && ts[from].kind == T::Hash { if made == 0 { self.edit(ts[from].at, ts[to - 1].end) } }
                    else if made > 0 && name != "doc" { self.push(What::Token(T::Hash), &ts[from]); self.attribute = true; self.token(&ts[to - 1], Place::Other, made, nest)?; self.attribute = false }
                    from = to;
                }
                i = next;
                continue;
            }
            // `#![doc = ".."]`
            if made > 0 && t.kind == T::Hash && text(ts, i + 1) == "!" && ts.get(i + 2).is_some_and(|b| text(&b.kids, 0) == "doc") { i += 3; continue }
            if test && fresh { self.test_attribute(t) }
            fresh = false;
            if item.is_empty() && matches!(&*t.text, "fn" | "struct" | "enum" | "union" | "impl" | "trait" | "mod" | "use" | "const" | "static" | "type") && t.kind != T::Str {
                item = &t.text;
                // What is in a body is a part of what the body belongs to.
                if place == Place::Items && !self.body && matches!(item, "fn" | "const" | "static") { self.item += 1; if made > 0 { self.push(What::Item, t) } }
            }
            if (&*t.text == "assert" || &*t.text == "debug_assert") && text(ts, i + 1) == "!" && matches!(self.meant(&t.text), Ok(None)) && let Some(g) = ts.get(i + 2) && let Some(m) = self.asserted(&g.kids, made) {
                let m = m.map_err(|m| self.wrong(t, g.end, &t.text, &m))?;
                let more = self.known(ts, i + 2, made)?;
                self.with_text(ts, i, &m, made, nest)?;
                self.more -= more;
                i += 3;
                continue;
            }
            let used = || ts[..i - 2].iter().rev().take_while(|x| matches!(x.kind, T::Pub | T::LParen | T::LBracket | T::Hash | T::OuterDoc)).any(|a| a.kind == T::LBracket && text(&a.kids, 0) == "macro_use");
            if t.kind == T::Semi && item == "mod" && place == Place::Items && i >= 1 {
                if made > 0 { return Err(diag("unsupported", t.at, t.end, format!("a macro cannot bring in the file of a module; write `mod {};` outside of it", ts[i - 1].text))) }
                self.other_file(ts, i, i >= 2 && used())?;
            }
            let module = t.kind == T::LBrace && item == "mod";
            let inside = if t.kind != T::LBrace { Place::Other } else if matches!(item, "mod" | "impl" | "trait") { Place::Items } else { Place::Statements };
            let known = self.defs.len();
            if module {
                let seen_in = self.seen_in(ts, i);
                let name = &ts[i.saturating_sub(1)].text;
                if place == Place::Statements && !self.rooms.last().is_some_and(|r| r.iter().any(|m| m.0 == *name)) { self.add_room(name) }
                self.module.push(if place == Place::Statements { self.in_block(name) } else { None }.unwrap_or_else(|| name.clone()));
                let here = self.here();
                Rc::make_mut(&mut self.modules).insert(here, seen_in);
            }
            // Of brackets, only those that a macro gets can have a format string in them.
            let first = if t.kind == T::Open { self.is_first(ts, i, 1) } else { i >= 2 && text(ts, i - 1) == "!" && ts[i - 2].kind == T::Ident && !matches!(text(ts, i - 2), "vec" | "matches") };
            let first = std::mem::replace(&mut self.first, first);
            let attribute = self.attribute;
            let compares = self.compares;
            if t.kind != T::Open { self.compares = i >= 2 && text(ts, i - 1) == "!" && matches!(text(ts, i - 2), "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne") }
            self.attribute |= item == "use";
            let body = self.body;
            self.body |= inside == Place::Statements;
            self.blocks += (inside == Place::Statements) as u32;
            let more = if i >= 2 && text(ts, i - 1) == "!" { self.known(ts, i, made)? } else { 0 };
            let rooms = if module { std::mem::take(&mut self.rooms) } else { vec![] };
            if inside == Place::Statements {
                self.rooms.push(vec![]);
                for (n, m) in t.kids.iter().enumerate().skip(2) { if m.kind == T::LBrace && text(&t.kids, n - 2) == "mod" { self.add_room(&t.kids[n - 1].text) } }
            }
            self.token(t, inside, made, nest)?;
            self.more -= more;
            if inside == Place::Statements { self.rooms.pop(); }
            (self.first, self.attribute, self.body, self.compares) = (first, attribute, body, compares);
            self.blocks -= (inside == Place::Statements) as u32;
            if module { self.module.pop(); self.rooms = rooms }
            // What is defined in a block is not known after it.
            if t.kind == T::LBrace && !(module && i >= 2 && used()) { self.defs.truncate(known) }
            let ends = t.kind == T::Semi || t.kind == T::LBrace && !matches!(item, "const" | "static" | "use" | "type");
            if ends { (item, fresh) = ("", true) }
            i += 1;
        }
        self.testing = testing;
        Ok(())
    }
    /// From which module on the one is seen whose name stands before `i`.
    fn seen_in(&self, ts: &[Tree], i: usize) -> String {
        let of = (0..i).rev().find(|&j| text(ts, j) == "mod").unwrap_or(0);
        match (of.checked_sub(1).map(|j| &ts[j]), of.checked_sub(2).map_or("", |j| text(ts, j))) {
            (Some(p), _) if p.kind == T::Pub => String::new(),
            (Some(p), "pub") if text(&p.kids, 0) == "crate" => self.root_module().into(),
            (Some(p), "pub") if text(&p.kids, 0) == "super" => self.path(&["super"]).unwrap_or_default(),
            _ => self.here(),
        }
    }
    /// The bracket at `i` belongs to a macro of rustc's own that stays as it is. What is in it is in so many more.
    fn known(&mut self, ts: &[Tree], i: usize, made: u32) -> Result<u32, Diag> {
        if ts[i - 2].kind != T::Ident || close(&ts[i].text).is_empty() { return Ok(0) }
        let (own, inside) = builtins::levels(&ts[i - 2].text, &ts[i].kids);
        if made + self.more + 1 + own > LIMIT { return Err(self.wrong(&ts[i - 2], ts[i].end, &ts[i - 2].text, TOO_DEEP)) }
        self.more += inside;
        Ok(inside)
    }
    /// One token, or a bracket with what is in it.
    fn token(&mut self, t: &Tree, inside: Place, made: u32, nest: u32) -> Result<(), Diag> {
        if t.kind == T::Open {
            let known = self.defs.len();
            let group = t.frag.and_then(Kind::group);
            // A text is one also as the first argument of `println!`.
            let group = group.filter(|g| !matches!(&*t.kids, [s] if s.kind == T::Str) && !(self.attribute && matches!(g, Group::Literal | Group::Type | Group::Path)));
            if let Some(g) = group { self.push(What::Open(g, false), t) }
            let place = match t.frag { Some(Kind::Statement) => Place::Statements, Some(Kind::Item) => Place::Items, _ => Place::Other };
            self.scope(&t.kids, place, made, nest + 1, false)?;
            if group.is_some() { self.push(What::Close(in_file(&t.kids)), t) }
            if t.frag != Some(Kind::Statement) { self.defs.truncate(known) }
            return Ok(());
        }
        if made > 0 { self.push(What::Token(t.kind), t) }
        let shut = close(&t.text);
        if shut.is_empty() { return Ok(()) }
        self.scope(&t.kids, inside, made, nest + 1, false)?;
        if made > 0 {
            let kind = match shut { ")" => T::RParen, "]" => T::RBracket, _ => T::RBrace };
            self.push(What::Token(kind), &Tree { text: shut.into(), ..t.clone() });
        }
        Ok(())
    }
    /// Can the `n` trees from `at` on be a format string? What they stand in may say no.
    fn is_first(&self, ts: &[Tree], at: usize, n: usize) -> bool { builtins::may_be_format(&ts[..at], self.compares) && self.first && matches!(text(ts, at + n), "" | ",") }
    fn test_attribute(&mut self, t: &Tree) {
        for (kind, s) in [(T::Hash, "#"), (T::LBracket, "["), (T::Ident, "cfg"), (T::LParen, "("), (T::Ident, "test"), (T::RParen, ")"), (T::RBracket, "]")] {
            self.push(What::Token(kind), &Tree { at: t.at, end: t.end, call: t.call, ..Tree::new(kind, s, t.at) });
        }
    }

    /// `macro_rules!` at `at`, after attributes from `from` on. Gives what comes after it.
    fn define(&mut self, ts: &[Tree], from: usize, attrs: &[Attribute], at: usize, place: Place, made: u32) -> Result<usize, Diag> {
        let t = &ts[at];
        let (Some(name), Some(rules)) = (ts.get(at + 2).filter(|n| n.kind == T::Ident), ts.get(at + 3).filter(|r| !close(&r.text).is_empty())) else {
            return Err(self.wrong(t, t.end, "macro_rules", "expected a name and rules in brackets"));
        };
        let wrong = |e: &Self, m: &str| { let (kind, m) = match m.strip_prefix("unsupported: ") { Some(m) => ("unsupported: ", m), None => ("", m) }; e.wrong(t, rules.end, "macro_rules", &format!("{kind}definition of `{}`: {m}", name.text)) };
        if place == Place::Other { return Err(wrong(self, "a macro cannot be defined inside of an expression")) }
        if crate::names::is_library(&name.text) { return Err(crate::names::only_the_library(&name.text, (name.at, name.end))) }
        let mut exported = false;
        for a in attrs {
            exported |= a.is_export();
            if a.name == "macro_export" && !a.is_export() { return Err(wrong(self, "unsupported: `#[macro_export]` with something in parentheses; name the macros in it with `$crate::`")) }
            if !a.is_test() && !a.is_idle() && !a.is_export() { return Err(wrong(self, &format!("unsupported: `#[{}]` before a macro", a.name))) }
        }
        let list = Rc::new(rules::definition(&rules.kids).map_err(|m| wrong(self, &m))?);
        let abroad = if place == Place::Items && self.within != 0 { self.abroad(rules) } else { None };
        self.count = self.new_id(ts, (from, at + 4), made);
        let def = Def { name: name.text.clone(), rules: list, id: self.count, within: self.within, test: self.testing, exported, used: 0, home: self.here().into(), blocks: self.blocks, abroad };
        let path = self.path(&["crate", &name.text]).unwrap_or_default();
        if exported && Rc::make_mut(&mut self.paths).insert(path, Known { def: def.clone(), seen_in: String::new() }).is_some() { return Err(wrong(self, "another macro of this name has `#[macro_export]` or a `use` too")) }
        self.defs.push(def);
        let mut i = at + 4;
        if rules.kind != T::LBrace { if text(ts, i) != ";" { return Err(wrong(self, "expected `;` after it")) } i += 1 }
        if place == Place::Statements { let id = self.count; self.push(What::Defined(id), t) }
        if made == 0 { self.edit(ts[from].at, ts[i - 1].end) }
        Ok(i)
    }

    /// The path in the file that these names mean here, or None if there cannot be one.
    fn path(&self, names: &[&str]) -> Option<String> {
        let mut all: Vec<&str> = self.module.iter().map(|m| &**m).collect();
        // Only `super` may stand after `self` and `super`.
        let mut may_go_up = true;
        for (i, n) in names.iter().enumerate() {
            match *n {
                "crate" if i == 0 => { all.truncate(!self.root_module().is_empty() as usize); may_go_up = false }
                // As `$crate` of a macro of another crate.
                n if i == 0 && names.len() > 1 && n.contains(CRATE) => { all.clear(); all.push(n); may_go_up = false }
                "self" if i == 0 => {}
                "super" if may_go_up => { all.pop().filter(|m| !m.contains(CRATE))?; }
                "crate" | "self" | "super" => return None,
                n => {
                    // A macro has no such name, so this is only asked for a module.
                    let inner = if i == 0 && names.len() > 1 { self.in_block(n) } else { None };
                    if let Some(name) = inner { all.push(&name); return Some([&all.join("::"), "::", &names[1..].join("::")].concat()) }
                    // The name of a crate, if nothing else in this one can have it.
                    match self.crates.of(self.root_module(), n).filter(|_| i == 0 && names.len() > 1) { Some(None) => return None, Some(Some(c)) => { all.clear(); all.push(c) } None => all.push(n) }
                    may_go_up = false
                }
            }
        }
        Some(all.join("::"))
    }
    /// The name in paths of a module in the innermost block that has one with this name.
    fn in_block(&self, name: &str) -> Option<Rc<str>> { self.rooms.iter().rev().flatten().find(|m| *m.0 == *name).map(|m| m.1.clone()) }
    fn add_room(&mut self, name: &Rc<str>) {
        self.inner += 1;
        let inner = format!("{name}{}{}", crate::modules::BLOCK, self.inner).into();
        if let Some(room) = self.rooms.last_mut() { room.push((name.clone(), inner)) }
    }
    /// The module around all in the crate that is read now.
    fn root_module(&self) -> &str { self.module.first().filter(|m| m.contains(CRATE)).map_or("", |m| m) }
    /// The module that is read now.
    fn here(&self) -> String { self.module.join("::") }
    /// What has this name in it through a `use` or `#[macro_export]`.
    fn named(&self, name: &str) -> Option<&Known> { self.paths.get(&self.path(&[name])?) }
    /// A `use` at `at` that brings macros is not for the parser. Gives what comes after it, or None if this is something else.
    fn import(&mut self, ts: &[Tree], from: usize, mut at: usize, place: Place, made: u32) -> Result<Option<usize>, Diag> {
        let start = at;
        if ts.get(at).is_some_and(|t| t.kind == T::Pub) { at += 1 + ts.get(at + 1).is_some_and(|t| t.kind == T::LParen) as usize }
        if text(ts, at) != "use" { return Ok(None) }
        let Some(n) = ts[at..].iter().position(|t| t.kind == T::Semi) else { return Ok(None) };
        let list = &ts[at + 1..at + n];
        fn brought<'t>(ts: &'t [Tree], e: &Expander) -> Option<&'t Tree> {
            ts.iter().enumerate().find_map(|(i, t)| {
                if !t.kids.is_empty() { return brought(&t.kids, e) }
                let last = matches!(text(ts, i + 1), "" | "," | "as");
                (last && (e.defs.iter().any(|d| d.name == t.text) || e.paths.keys().any(|k| k.rsplit("::").next() == Some(&t.text)))).then_some(t)
            })
        }
        let Some(name) = brought(list, self) else {
            unread(list, &mut vec![], (ts[at].at, ts[at + n].end), self);
            return Ok(None);
        };
        // It brings something else of that name, if no macro has the path. One that gets it later is found by `check_all`.
        let known = self.unread.len();
        unread(list, &mut vec![], (ts[at].at, ts[at + n].end), self);
        let paths: Vec<_> = self.unread[known..].iter().map(|u| u.1.clone()).collect();
        let is_other = |e: &mut Expander, path: &[Rc<str>]| {
            let path: Vec<&str> = path.iter().map(|n| &**n).collect();
            let Some(last) = path.last().filter(|_| path.len() > 1) else { return false };
            *last == "*" || !(matches!(path[0], "std" | "core") && STANDARD.contains(last)) && e.path(&path).is_some_and(|p| !e.paths.contains_key(&p)) && !e.has_star_at(&path)
        };
        if paths.iter().all(|p| is_other(self, p)) { return Ok(None) }
        self.unread.truncate(known);
        let refuse = |m: &str| Err(diag("unsupported", name.at, name.end, format!("macro `{}!` cannot be imported here: {m}", name.text)));
        let names: Vec<&str> = list.iter().filter(|t| t.kind != T::PathSep).map(|t| &*t.text).collect();
        let (path, alias) = match &names[..] { [path @ .., "as", alias] if !path.is_empty() => (path, *alias), path => (path, *path.last().unwrap_or(&"")) };
        if list.iter().any(|t| !t.kids.is_empty()) || list.first().is_some_and(|t| t.kind == T::PathSep && !path.first().is_some_and(|n| matches!(self.crates.of(self.root_module(), n), Some(Some(_))))) || path.contains(&"as") { return refuse("write a `use` of its own for it") }
        if attributes(&ts[..start], from).0.iter().any(|a| !a.is_idle()) { return refuse("it has an attribute") }
        // The same `use` brings an item of that name as well.
        let words: Vec<&str> = self.src.split(|c: char| c != '_' && !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        if words.windows(2).any(|w| *w[1] == *name.text && matches!(w[0], "fn" | "struct" | "enum" | "mod" | "trait" | "const" | "static" | "type" | "union" | "mut")) { return refuse("something else has this name too") }
        if self.is_declared_at(path, &name.text) { return refuse("something else has this name in the file that it comes from") }
        let def = match path {
            [one] => match self.meant(one) { Ok(def) => { self.take(name, def.as_ref()); def }, Err(m) => return refuse(m) },
            _ => self.lookup(path),
        };
        let Some(def) = def else { return refuse("it is not known before this") };
        if def.test && !self.testing || self.is_ambiguous(&name.text) { return refuse("it is not known everywhere") }
        if place == Place::Statements {
            // A block with a `use` of its own means that.
            fn has_own(ts: &[Tree], name: &str) -> bool { ts.split(|t| t.kind == T::Semi || t.kind == T::LBrace).any(|s| s.iter().any(|t| &*t.text == "use") && s.last().is_some_and(|t| &*t.text == name)) }
            fn calls(ts: &[Tree], name: &str) -> bool { (0..ts.len()).any(|i| !has_own(&ts[i].kids, name) && calls(&ts[i].kids, name) || text(ts, i) == name && (text(ts, i + 1) == "!" || i > 0 && text(ts, i - 1) == "use")) }
            if calls(&ts[..from], alias) { return refuse("it is called before this") }
            // Those of blocks that have ended are gone.
            if self.defs.iter().any(|d| (d.used, d.blocks) == (self.module.len() + 1, self.blocks) && *d.name == *alias) { return refuse("the name is there twice") }
            self.defs.push(Def { name: alias.into(), used: self.module.len() + 1, home: self.here().into(), blocks: self.blocks, ..def })
        } else {
            let here = self.here();
            let seen_in = match (ts[start].kind == T::Pub, ts.get(start + 1)) {
                (false, _) => here,
                (true, Some(p)) if p.kind == T::LParen => match if p.kids.len() == 1 && p.kids[0].kids.is_empty() { text(&p.kids, 0) } else { "" } { "crate" => self.root_module().into(), "self" => here, "super" => match self.path(&["super"]) { Some(up) => up, None => return refuse("there is no module around this one") }, _ => return refuse("this kind of `pub` is not supported") },
                _ if def.exported => String::new(),
                _ => return refuse("it is only public with `#[macro_export]`; write `pub(crate)`"),
            };
            let Some(path) = self.path(&[alias]) else { return refuse("this is no name for it") };
            if Rc::make_mut(&mut self.paths).insert(path, Known { def, seen_in }).is_some() { return refuse("the name is there twice") }
        }
        if made == 0 { self.edit(ts[from].at, ts[at + n].end) }
        Ok(Some(at + n + 1))
    }
    /// The macro with this path.
    fn lookup(&self, path: &[&str]) -> Option<Def> {
        let whole = self.path(path)?;
        let known = self.paths.get(&whole)?;
        let here = self.here();
        let is_in = |module: &str| module.is_empty() || here.strip_prefix(module).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"));
        // Each module on the way must be seen as well.
        let open = whole.match_indices("::").all(|(at, _)| is_in(&whole[..at]) || self.modules.get(&whole[..at]).is_some_and(|m| is_in(m)));
        (open && is_in(&known.seen_in) && known.def.within == 0).then(|| known.def.clone())
    }

    /// The macro of this file that a name without a path means here. A `macro_rules!` goes before a `use` of the same module,
    /// if that is in the same block or around it. In all other cases with two macros rustc finds the name ambiguous.
    fn meant(&self, name: &str) -> Result<Option<Def>, &'static str> {
        let last = |used: usize| self.defs.iter().rev().find(|d| d.used == used && *d.name == *name);
        let (defined, used) = (last(0), last(self.module.len() + 1));
        let brought = used.or(self.named(name).map(|k| &k.def));
        match (defined, brought) {
            (Some(a), Some(b)) if a.id != b.id && !(*a.home == *self.here() && used.is_none_or(|u| u.blocks <= a.blocks)) => Err("ambiguous: a `use` or `#[macro_export]` gives this name to another macro"),
            (a, b) => Ok(a.or(b).cloned()),
        }
    }
    /// Note this if something further down can change it.
    fn take(&self, name: &Tree, meant: Option<&Def>) {
        let here = self.here();
        if meant.is_some_and(|d| d.used > 0 || *d.home == *here) || self.named(&name.text).is_some() { return }
        self.taken.borrow_mut().entry((here, name.text.clone(), meant.map_or(0, |d| d.id))).or_insert((name.at, name.end));
    }
    /// Now that all is read: does a name mean something else than it was taken for?
    fn check_names(&mut self) -> Result<(), Diag> {
        let (unread, taken) = (std::mem::take(&mut self.unread), self.taken.take());
        self.check_all(unread.into_iter().map(|u| (0, u)).collect(), taken.into_iter().map(|t| (0, t)).collect()).map_err(|e| e.1)
    }
    /// The same for several files, each with its number.
    fn check_all(&mut self, unread: Vec<(usize, several::Unread)>, mut taken: Vec<(usize, several::Taken)>) -> Result<(), (usize, Diag)> {
        let mut globs: HashMap<String, Vec<String>> = HashMap::new();
        let mut named = vec![];
        for (file, (module, path, at)) in unread {
            self.module = module;
            let path: Vec<&str> = path.iter().map(|n| &**n).collect();
            match &path[..] {
                [of @ .., "*"] => if let Some(of) = self.path(of) { globs.entry(self.here()).or_default().push(of) },
                _ => named.push((file, at, self.lookup(&path).is_some(), self.path(&path).unwrap_or_default())),
            }
        }
        // The module that this name is in, and those that a `*` brings all of there.
        let all_of = |module: &str| {
            let (mut all, mut i) = (vec![module.to_string()], 0);
            while i < all.len() { for g in globs.get(&all[i]).into_iter().flatten() { if !all.contains(g) { all.push(g.clone()) } } i += 1 }
            all
        };
        let in_module = |module: &str, name: &str| self.paths.get(&if module.is_empty() { name.to_string() } else { format!("{module}::{name}") });
        for (file, at, is, path) in named {
            let (module, name) = path.rsplit_once("::").unwrap_or(("", &path));
            if is || all_of(module)[1..].iter().any(|m| in_module(m, name).is_some()) { return Err((file, diag("unsupported", at.0, at.1, format!("macro `{name}!` cannot be imported here: it is not known before this")))) }
        }
        taken.sort_by_key(|(file, (_, at))| (*file, *at));
        for (file, ((module, name, id), at)) in taken {
            if all_of(&module).iter().any(|m| in_module(m, &name).is_some_and(|k| k.def.id != id)) { return Err((file, diag("unsupported", at.0, at.1, format!("`{name}!` means a macro that is only known after this, or through a `use` with `*`; name it in a `use` before this")))) }
        }
        Ok(())
    }

    /// The names in the path of a call. None if that begins with `::` and what is no crate for sure.
    fn names_of<'t>(&self, path: &'t [Tree]) -> Option<Vec<&'t str>> {
        let names: Vec<&str> = path.iter().filter(|t| t.kind != T::PathSep).map(|t| &*t.text).collect();
        (path[0].kind != T::PathSep || matches!(names[0], "std" | "core") || matches!(self.crates.of(self.root_module(), names[0]), Some(Some(_)))).then_some(names)
    }
    /// Does this file or `builtins` say what the call gives? The parser knows the others.
    fn is_ours(&self, ts: &[Tree], at: usize, n: usize) -> bool {
        let name = &ts[at + n - 3].text;
        if n > 3 {
            let Some(names) = self.names_of(&ts[at..at + n - 2]) else { return false };
            return self.lookup(&names).is_some() || matches!(names[..], ["std" | "core", name] if builtins::NAMES[1..].contains(&name) && (names[0] == "std" || name != "dbg"))
        }
        let meant = self.meant(name);
        if let Ok(def) = &meant { self.take(&ts[at], def.as_ref()) }
        !matches!(meant, Ok(None)) || builtins::NAMES[1..].contains(&&**name)
    }
    /// What a call becomes, one step. `site` stands for all tokens that are new.
    fn expand(&mut self, ts: &[Tree], at: usize, n: usize, site: &Tree) -> Res<Vec<Tree>> {
        let (name, group) = (&ts[at + n - 3].text, &ts[at + n - 1]);
        let def = if n > 3 {
            self.names_of(&ts[at..at + n - 2]).and_then(|names| self.lookup(&names))
        } else if self.is_ambiguous(name) {
            return Err("ambiguous, since more than one macro of this name may be meant: a macro made this definition".into());
        } else { self.meant(name)? };
        let Some(def) = def else { return self.builtin(name, &group.kids, site) };
        if def.within == several::ELSEWHERE && def.abroad.as_ref().is_some_and(|a| a.is_none()) { return Err("unsupported: a macro in another file made this one from parts of itself and of others; write its definition out".into()) }
        if def.test && !self.testing { return Err("unsupported: this macro is only for tests, and the call is not".into()) }
        let args = Arguments::new(&group.kids);
        for rule in def.rules.iter() {
            let Some(found) = rule.fits(&args)? else { continue };
            let number = self.expansion(def.id);
            let (contexts, numbers) = (&mut self.contexts, &mut self.numbers);
            let mut mark = |c: u32| *numbers.entry((c, number)).or_insert_with(|| { contexts.push((c, number)); contexts.len() as u32 - 1 });
            return Give { rule, found: &found, at: (site.at, site.end), call: site.call, mark: &mut mark, left: &mut self.left }.all();
        }
        Err("no rule fits these arguments".into())
    }
    /// A new expansion of this macro, in the one that is read now.
    fn expansion(&mut self, def: u32) -> u32 { self.expansions.push((def, self.within)); self.expansions.len() as u32 - 1 }
    /// The context of a token of a library macro.
    fn mark(&mut self, number: u32) -> u32 {
        let Expander { contexts, numbers, .. } = self;
        *numbers.entry((0, number)).or_insert_with(|| { contexts.push((0, number)); contexts.len() as u32 - 1 })
    }
    /// The call in the file that `ts[at]` is of: itself, if that stands there.
    fn site(&mut self, ts: &[Tree], at: usize, n: usize) -> Tree {
        let t = &ts[at];
        if t.call != 0 { return Tree { call: t.call, end: t.end, ..Tree::new(T::Open, "", t.at) } }
        self.calls.push(Call { name: (&*ts[at + n - 3].text).into(), at: t.at, end: ts[at + n - 1].end });
        Tree { call: self.calls.len() as u32, end: ts[at + n - 1].end, ..Tree::new(T::Open, "", t.at) }
    }

    #[allow(clippy::too_many_arguments)]
    fn call(&mut self, ts: &[Tree], at: usize, (n, kind): (usize, Group), place: Place, made: u32, nest: u32, test: bool) -> Result<(), Diag> {
        let (name, group) = (&ts[at + n - 3].text, &ts[at + n - 1]);
        let end = if ts[at].call == 0 { group.end } else { ts[at].end };
        let own = self.meant(name).is_ok_and(|d| d.is_none()).then(|| builtins::levels(name, &group.kids));
        self.level = made + self.more + 1;
        if self.level + own.map_or(0, |o| o.0) > LIMIT { return Err(self.wrong(&ts[at], end, name, TOO_DEEP)) }
        let site = self.site(ts, at, n);
        let before = self.expansions.len() as u32;
        let body = self.expand(ts, at, n, &site).map_err(|m| self.wrong(&ts[at], end, name, &m))?;
        let one = |ts: &[Tree]| matches!(ts, [t] if t.kind == T::Str);
        if one(&body) || matches!(&body[..], [t] if t.kind == T::Open && one(&t.kids)) {
            // As a format string: rustc lets it take only arguments, no names in scope.
            let shown = if body[0].kind == T::Open { &body[0].kids[0].text } else { &body[0].text };
            if self.is_first(ts, at, n) && builtins::takes_names(shown) {
                return Err(self.wrong(&ts[at], end, name, "unsupported: a name in braces in text made by a macro; write the text out"));
            }
            if kind == Group::Call { let t = if body[0].kind == T::Open { &body[0].kids[0] } else { &body[0] }; self.push(What::Token(T::Str), t); return Ok(()) }
        }
        let outer = self.within;
        if self.expansions.len() as u32 > before { self.within = before }
        let known = self.defs.len();
        self.push(What::Open(kind, ts[at].call == 0), &site);
        let first = self.is_first(ts, at, n);
        let first = std::mem::replace(&mut self.first, first);
        self.whole = place == Place::Statements && kind != Group::Call;
        let more = own.map_or(0, |o| o.1.max(1) - 1);
        self.more += more;
        self.scope(&body, place, made + 1, nest + 1, test)?;
        self.more -= more;
        self.first = first;
        self.push(What::Close(ts[at].call == 0), &site);
        self.within = outer;
        if place == Place::Other { self.defs.truncate(known) }
        Ok(())
    }

    /// The message of an `assert!` without one, if macros change its condition: it shows that as it was written.
    fn asserted(&self, ts: &[Tree], made: u32) -> Option<Res<String>> {
        let n = ts.iter().position(|t| t.kind == T::Comma).unwrap_or(ts.len());
        if n + 1 < ts.len() || n == 0 { return None }
        fn changes(e: &Expander, ts: &[Tree]) -> bool {
            (0..ts.len()).any(|i| ts[i].kind == T::Open || changes(e, &ts[i].kids) || call_at(ts, i).is_some_and(|(n, _)| e.is_ours(ts, i, n)))
        }
        // Macros write their tokens apart, which does not show.
        fn calls(ts: &[Tree]) -> bool { (0..ts.len()).any(|i| call_at(ts, i).is_some() || calls(&ts[i].kids)) }
        (made > 0 && calls(&ts[..n]) || changes(self, &ts[..n])).then(|| builtins::condition(&ts[..n]))
    }
    /// `assert!(..)` at `i` with this message.
    fn with_text(&mut self, ts: &[Tree], i: usize, m: &str, made: u32, nest: u32) -> Result<(), Diag> {
        let g = &ts[i + 2];
        let new = |kind, s: &str| Tree { at: g.at, end: g.end, call: g.call, ..Tree::new(kind, s, g.at) };
        let shown = format!("{:?}", format!("assertion failed: {m}").replace('{', "{{").replace('}', "}}"));
        let comma = g.kids.last().is_some_and(|t| t.kind == T::Comma);
        if made > 0 { for t in [&ts[i], &ts[i + 1]] { self.push(What::Token(t.kind), t) } self.push(What::Token(T::LParen), &new(T::LParen, "(")) }
        self.scope(&g.kids, Place::Other, made, nest + 1, false)?;
        if !comma { self.push(What::Token(T::Comma), &new(T::Comma, ",")) }
        self.push(What::Token(T::Str), &new(T::Str, &shown));
        if made > 0 { self.push(What::Token(T::RParen), &new(T::RParen, ")")) } else { self.edit(g.end - 1, g.end - 1) }
        Ok(())
    }
}

// ------------------------------------------------ Printing

/// Where a token is that macros made, and where it was written.
struct Spot {
    at: u32,
    /// The token in the file, or the call that made it, by number.
    from: u32,
    to: u32,
    call: u32,
    line: u32,
    col: u32,
    /// Where the file goes on after an edit: this holds up to the end of the line.
    after: bool,
}
/// The way back from the text with all calls replaced.
pub struct Map { spots: Vec<Spot>, calls: Vec<Call>, lines: Vec<u32>, /** Of the edits: where each ends, and how much later that is than in the file. */ ends: Vec<(u32, i64)> }

/// Line and column in a file, counted from 0 and 1.
struct Lines<'a> { src: &'a str, starts: Vec<u32>, last: (u32, u32, u32) }
impl<'a> Lines<'a> {
    fn new(src: &'a str) -> Self { Lines { src, starts: std::iter::once(0).chain(src.match_indices('\n').map(|(p, _)| p as u32 + 1)).collect(), last: (0, 0, 1) } }
    fn of(&mut self, at: u32) -> (u32, u32) {
        let line = self.starts.partition_point(|s| *s <= at) as u32 - 1;
        let start = self.starts[line as usize];
        // Tokens mostly come in their order, so a long line is read once.
        let (from, col) = if start <= self.last.0 && self.last.0 <= at { (self.last.0, self.last.2) } else { (start, 1) };
        let col = col + crate::columns::count(&self.src.as_bytes()[from as usize..at as usize]);
        self.last = (at, line, col);
        (line, col)
    }
}

/// Do its first and last token stand in the file?
fn in_file(ts: &[Tree]) -> bool {
    let is = |t: Option<&Tree>| t.is_some_and(|t| if t.kind == T::Open { in_file(&t.kids) } else { t.call == 0 });
    is(ts.first()) && is(ts.last())
}
/// Does what this token means depend on its context? That is so for names that may be of a local, and for texts with such in them.
fn has_context(ps: &[Piece], i: usize) -> bool {
    let text = |i: usize| ps.get(i).filter(|p| matches!(p.what, What::Token(_))).map_or("", |p| &*p.text);
    ps[i].context != 0 && match ps[i].what {
        What::Token(T::Ident) => !matches!(text(i + 1), "::" | "!") && (i == 0 || !matches!(text(i - 1), "::" | ".")),
        What::Token(T::SelfValue) => text(i + 1) != "::",
        What::Token(T::Lifetime) => true,
        What::Token(T::Str) => builtins::takes_names(&ps[i].text),
        _ => false,
    }
}

impl Expander<'_> {
    /// The contexts in each item get numbers from 1 on as they come, so that it stays the same when others change.
    fn number(&self) -> Vec<HashMap<u32, (u32, u32)>> {
        let mut all: Vec<HashMap<u32, (u32, u32)>> = vec![];
        let mut item = u32::MAX;
        for e in &self.edits {
            if e.item != item || all.is_empty() { all.push(HashMap::new()); item = e.item }
            for (i, p) in e.pieces.iter().enumerate() {
                if matches!(p.what, What::Item) { all.push(HashMap::new()) }
                if !has_context(&e.pieces, i) { continue }
                let (map, mut c) = (all.last_mut().unwrap(), p.context);
                while c != 0 && !map.contains_key(&c) { let n = map.len() as u32 + 1; map.insert(c, (n, self.contexts[c as usize].0)); c = self.contexts[c as usize].0 }
            }
            // The last item of an edit may go on after it only if none began in it.
            if e.pieces.iter().any(|p| matches!(p.what, What::Item)) { item = u32::MAX }
        }
        all
    }

    fn print(self) -> Result<(String, Map), Diag> {
        let numbers = self.number();
        let (mut text, mut spots, mut ends) = (String::with_capacity(self.src.len() * 2), vec![], vec![]);
        let mut lines = Lines::new(self.src);
        let (mut prev, mut item, mut segment) = (0, u32::MAX, 0usize);
        let is_call = |g: Group| matches!(g, Group::Call | Group::Calls | Group::Braces);
        for e in &self.edits {
            text.push_str(&self.src[prev..e.start as usize]);
            if e.item != item || segment == 0 { segment += 1; item = e.item }
            let mut open = vec![];
            // Does what was written in the file stand in another order here?
            let mut last = 0;
            let moved = e.pieces.iter().filter(|p| p.call == 0 && matches!(p.what, What::Token(_))).any(|p| std::mem::replace(&mut last, p.at) > p.at);
            for (i, p) in e.pieces.iter().enumerate() {
                let map = &numbers[segment - 1];
                let mut at = text.len() as u32;
                // Paths stay in one piece.
                let path = |i: usize| e.pieces.get(i).is_some_and(|p| matches!(p.what, What::Token(T::PathSep)));
                let (starts, stops) = match p.what { What::Token(_) => (p.call == 0 && !path(i) && !path(i.wrapping_sub(1)), p.call == 0 && !path(i) && !path(i + 1)), What::Open(_, f) => (f, false), What::Close(f) => (false, f), _ => (false, false) };
                let name = p.from == From::Name;
                // The mark after a token must not look like one before this.
                if !starts && text.ends_with(marks::FILE as char) { text.push(' ') }
                if starts && let Some(&call) = open.iter().rev().find(|c| **c != 0) {
                    // So that it is not taken for the mark after another token.
                    if !text.ends_with(|c: char| c == ' ' || c == marks::FILE as char && !name) { text.push(' ') }
                    if name {
                        let c = &self.calls[call as usize - 1];
                        let (line, col) = lines.of(c.at);
                        spots.push(Spot { at: text.len() as u32, from: c.at, to: c.end, call, line, col, after: false });
                        marks::name_of_file(&mut text)
                    } else if moved { marks::file_at(&mut text, p.at - e.start) } else { marks::file(&mut text) }
                    at = text.len() as u32;
                }
                match p.what {
                    What::Item => { segment += 1; continue }
                    What::Close(_) => {
                        marks::close(&mut text);
                        open.pop();
                        if stops && open.iter().any(|c| *c != 0) { marks::file(&mut text) }
                        continue;
                    }
                    What::Defined(def) => {
                        let mut pairs: Vec<(u32, u32)> = map.iter().filter(|c| self.expansions[self.contexts[*c.0 as usize].1 as usize].0 == def).map(|c| (c.1.0, map.get(&c.1.1).map_or(0, |o| o.0))).collect();
                        pairs.sort_unstable();
                        if !pairs.is_empty() { marks::defined(&mut text, &pairs) }
                        continue;
                    }
                    What::Open(g, _) => {
                        if is_call(g) && open.is_empty() { marks::open_outer(&mut text, g) } else { marks::open(&mut text, g) }
                        open.push(if is_call(g) { p.call } else { 0 });
                    }
                    What::Token(kind) => {
                        if has_context(&e.pieces, i) { if !text.ends_with(|c: char| c.is_ascii_control() || c == ' ') { text.push(' ') } marks::context(&mut text, map[&p.context].0) }
                        // One line for all of it, so that the lines after it stay as they are.
                        let long = (kind == T::Str || kind == T::Char) && p.text.contains('\n');
                        let shown = if long { builtins::one_line(kind, &p.text).map_err(|m| diag("unsupported", p.at, p.end, m))? } else { p.text.to_string() };
                        marks::token(&mut text, &shown);
                        at = (text.len() - shown.len()) as u32;
                        if stops && !name && open.iter().any(|c| *c != 0) { marks::file(&mut text) }
                    }
                }
                let (line, col) = lines.of(p.at);
                spots.push(Spot { at, from: p.at, to: p.end, call: p.call, line, col, after: false });
            }
            if e.pieces.iter().any(|p| matches!(p.what, What::Item)) { item = u32::MAX }
            // `a!()b` is two tokens.
            if e.pieces.iter().any(|p| !matches!(p.what, What::Item | What::Defined(_))) || e.pieces.is_empty() { text.push(' ') }
            text.extend(std::iter::repeat_n('\n', self.src[e.start as usize..e.end as usize].matches('\n').count()));
            let (line, col) = lines.of(e.end);
            spots.push(Spot { at: text.len() as u32, from: e.end, to: e.end, call: 0, line, col, after: true });
            ends.push((text.len() as u32, text.len() as i64 - e.end as i64));
            prev = e.end as usize;
        }
        text.push_str(&self.src[prev..]);
        let lines = std::iter::once(0).chain(text.match_indices('\n').map(|(p, _)| p as u32 + 1)).collect();
        Ok((text, Map { spots, calls: self.calls, lines, ends }))
    }
}

/// Where an item stands in its file: its first line, from 1, begin and end, and its first column.
#[derive(Clone, Copy)]
struct Stand { line: u32, start: u32, end: u32, col: u32 }

impl Map {
    /// For a text without macros, which is read like those with some: that counts characters, not how wide they are.
    fn plain(src: &str) -> Map {
        let (mut lines, mut spots, mut at) = (vec![], vec![], 0);
        for (n, l) in src.split('\n').enumerate() {
            lines.push(at);
            if !l.is_ascii() || l.contains('\t') { spots.push(Spot { at, from: at, to: at, call: 0, line: n as u32, col: 1, after: true }) }
            at += l.len() as u32 + 1;
        }
        Map { spots, calls: vec![], lines, ends: vec![] }
    }
    /// The token that holds `at`, or the end of the last edit before it.
    fn spot(&self, at: u32) -> Option<&Spot> { self.spots.partition_point(|s| s.at <= at).checked_sub(1).map(|i| &self.spots[i]) }
    /// Where this was in the file, if no macro made it.
    fn back(&self, at: u32) -> u32 { let n = self.ends.partition_point(|e| e.0 <= at); (at as i64 - n.checked_sub(1).map_or(0, |i| self.ends[i].1)) as u32 }
    fn made(&self, at: u32) -> Option<&Spot> { self.spot(at).filter(|s| !s.after) }
    fn report(&self, ds: &mut [Diag]) {
        for d in ds {
            // The text shows what the macros made only here.
            if d.message.bytes().any(marks::is_mark) { d.message.retain(|c| !(c.is_ascii() && marks::is_mark(c as u8))) }
            inner::shown(&mut d.message);
            d.fix = None;
            let last = d.end.max(d.start + 1) - 1;
            let (first, last) = (self.made(d.start), self.made(last));
            let call = [first, last].into_iter().flatten().map(|s| s.call).find(|c| *c != 0);
            if let Some(c) = call {
                let c = &self.calls[c as usize - 1];
                (d.start, d.end) = (c.at, c.end);
                d.message = format!("in `{}!`: {}", c.name, d.message);
                continue;
            }
            let start = first.map_or_else(|| self.back(d.start), |s| s.from);
            let end = last.map_or_else(|| self.back(d.end), |s| s.to);
            (d.start, d.end) = (start, end.max(start));
        }
    }

    /// Line and column in the file, both as `Pos` has them, of a place in an item.
    fn place(&self, at: u32) -> Option<(u32, u32)> {
        let s = self.spot(at)?;
        if !s.after { return Some((s.line, s.col)) }
        let line = self.lines.partition_point(|l| *l <= at) - 1;
        (self.lines[line] <= s.at).then_some((line as u32, s.col + at - s.at))
    }

    /// Replace the places in the code of an item by those in the file.
    fn positions(&self, src: &str, item: Stand, ir: &mut pon_ir::IrFn) { self.move_places(src, item.line.saturating_sub(1), (item.start, item.col), item.end, ir) }

    /// The same for the code of a `#[derive(..)]` that begins `above` lines before its item. It counts columns from the
    /// beginning of that line.
    fn derived_positions(&self, src: &str, item: Stand, above: u32, ir: &mut pon_ir::IrFn) {
        let line = item.line.saturating_sub(1 + above);
        self.move_places(src, line, (0, 1), item.end, ir)
    }

    /// `line`: the first one, from 0. `begin`: where something starts in it, and at which column.
    fn move_places(&self, src: &str, line: u32, begin: (u32, u32), end: u32, ir: &mut pon_ir::IrFn) {
        use pon_ir::{Inst, Pos, Term};
        let first = self.lines.get(line as usize).copied().unwrap_or(0);
        // No place in it moves unless an edit is in one of its lines.
        let next = self.spots.partition_point(|s| s.at < first);
        if self.spots.get(next).is_none_or(|s| s.at >= end) { return }
        let update = |pos: &mut Pos| {
            // Not a place: `Pos::CALLER`, `Pos::LIBRARY` and none at all.
            if matches!(pos.col, 0 | u32::MAX) { return }
            let Some(&start) = self.lines.get((line + pos.line) as usize) else { return };
            // `Lower::pos` counts characters from the beginning of the line, or of the item in its first one.
            let (from, n) = if start < begin.0 { (begin.0, pos.col.saturating_sub(begin.1)) } else { (start, pos.col) };
            let rest = &src[from as usize..];
            let at = from + rest.char_indices().nth(n.saturating_sub(1) as usize).map_or(rest.len(), |x| x.0) as u32;
            let Some(s) = self.spot(at) else { return };
            let (from, col) = if start <= s.at { (s.at, s.col) } else { (start, 1) };
            if s.after { pos.col = col + crate::columns::count(&src.as_bytes()[from as usize..at as usize]) } else { (pos.line, pos.col) = (s.line - line, s.col) }
        };
        for inst in &mut ir.insts {
            if let Inst::Bin { pos, .. } | Inst::Neg { pos, .. } | Inst::Bounds { pos, .. } | Inst::PanicBytes { pos, .. } | Inst::Call { caller: pos, .. } = inst { update(pos) }
        }
        for block in &mut ir.blocks { if let Term::Panic { pos, .. } = &mut block.term { update(pos) } }
    }

    /// Did places in an item with the same text move between two versions of the file, either of which may have no macros?
    fn moved(new: Option<&Map>, item: Stand, old: Option<&Map>, before: Stand) -> bool {
        let none = |m: &Map, i: Stand| m.place(i.start).is_none() && m.spots.get(m.spots.partition_point(|s| s.at < i.start)).is_none_or(|s| s.at >= i.end);
        match (new, old) { (None, None) => false, (Some(n), Some(o)) => !n.is_same(item, o, before), (Some(n), None) => !none(n, item), (None, Some(o)) => !none(o, before) }
    }
    /// The same for a whole text.
    fn differs(new: Option<&Map>, old: Option<&Map>) -> bool {
        let places = |m: &Map| m.spots.iter().map(|s| (s.at, s.line, s.col, s.after)).collect::<Vec<_>>();
        new.map(places) != old.map(places)
    }
    /// Do all tokens of an item with the same text stand at the same places as before, counted from its first line?
    fn is_same(&self, item: Stand, old: &Map, before: Stand) -> bool {
        fn places(m: &Map, i: Stand) -> impl Iterator<Item = (u32, u32, u32, bool)> {
            let (start, end, line) = (i.start, i.end, i.line.saturating_sub(1));
            let from = m.spots.partition_point(|s| s.at < start);
            m.spots[from..].iter().take_while(move |s| s.at < end).map(move |s| (s.at - start, s.line.wrapping_sub(line), s.col, s.after))
        }
        self.place(item.start).map(|p| p.1) == old.place(before.start).map(|p| p.1) && places(self, item).eq(places(old, before))
    }
}

// The system search skips long spans without a bang using vector loads.
// Only a bang immediately after macro_rules, whitespace or a comment can
// introduce a definition. Leave anything uncertain to the lexer.
fn may_define(src: &str) -> bool {
    unsafe extern "C" {
        fn memchr(ptr: *const u8, byte: i32, len: usize) -> *const u8;
    }
    let bytes = src.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let rest = &bytes[start..];
        // SAFETY: memchr reads at most rest.len() bytes of this live slice.
        let hit = unsafe { memchr(rest.as_ptr(), b'!' as i32, rest.len()) };
        if hit.is_null() {
            return false;
        }
        let i = hit as usize - bytes.as_ptr() as usize;
        start = i + 1;
        // What stands before most bangs answers at once: `(!x`, `a && !b`, `println!`.
        match &bytes[i.saturating_sub(2)..i] {
            [.., b'(' | b'!' | b'&' | b'|' | b'{' | b'[' | b',' | b'=' | b'*'] => continue,
            [b'l', b'n'] | [b'e', b'c'] | [b'e', b'q'] | [b'r', b't'] => continue,
            [a, b' '] if !a.is_ascii_whitespace() && *a != b'/' && !a.is_ascii_alphanumeric() && a.is_ascii() => continue,
            _ => {}
        }
        let before = src[..i].trim_end();
        // After a comment: `*/`, or one that ends with its line. The bang of
        // `//!` and those inside of a comment cannot be the one of a call.
        if before.ends_with("*/")
            || src[before.len()..i].contains('\n')
                && before
                    .rsplit('\n')
                    .next()
                    .is_some_and(|s| s.contains("//"))
            || builtins::NAMES.iter().any(|n| before.ends_with(n))
        {
            // A line that begins with `//` is a comment, or in a text or a
            // comment from before, up to where one of those could end.
            let line = src[..i].rfind('\n').map_or(0, |n| n + 1);
            let sure = src[line..].find(['\n', '"']).map_or(src.len(), |n| line + n);
            let sure = src[line..sure].find("*/").map_or(sure, |n| line + n);
            if i < sure && src[line..i].trim_start().starts_with("//") {
                start = sure;
                continue;
            }
            return true;
        }
    }
    false
}

pub fn expand(src: &str) -> Result<Option<(String, Maps)>, Vec<Diag>> { Ok(expand_file(src, "", &Outside::default())?.map(|(text, map)| (text, Maps::one(map)))) }

/// `file`: its name, for `file!()`.
pub fn expand_file(src: &str, file: &str, outside: &Outside) -> Result<Option<(String, Map)>, Vec<Diag>> {
    if !may_define(src) { return Ok(None) }
    let mut lexer = written(src);
    if src.starts_with('\u{feff}') { lexer.pos = 3 }
    let rest = &src[lexer.pos..];
    if rest.starts_with("#!") && !rest[2..].trim_start().starts_with('[') { lexer.pos += rest.find('\n').unwrap_or(rest.len()) }
    // A comment at the beginning can have a complete example in it.
    let pos = lexer.pos;
    lexer.next();
    if lexer.start as usize > pos && !may_define(&src[lexer.start as usize..]) { return Ok(None) }
    lexer.pos = pos;
    // A mark that someone wrote is an error, so all must be read then.
    let all = src.bytes().any(marks::is_mark);
    let ts = trees(&mut lexer, 0, "", 0, if all { Read::All } else { Read::Own }).map_err(|d| vec![d])?;
    let mut e = Expander::new(src, file, outside);
    e.scope(&ts, Place::Items, 0, 0, false).map_err(|d| vec![d])?;
    e.check_names().map_err(|d| vec![d])?;
    if e.edits.is_empty() { return Ok(None) }
    inner::number(src, &mut e.edits);
    e.print().map(Some).map_err(|d| vec![d])
}
