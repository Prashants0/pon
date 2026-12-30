//! `#[cfg(..)]`, `#[cfg_attr(..)]`, `cfg!(..)` and attributes that change nothing, as rustc has them: the text of a file for
//! one way to build it. What is not there is replaced by spaces, so everything else keeps its place, line and column. The
//! strict grammar walks over the file for that and knows where each thing ends. Nothing here runs for a file that has no
//! errors without it, so what the rest of the compiler knows of attributes comes first.
use super::*;
use crate::cfg::{ALWAYS, TESTS, condition, with_features};

/// What an attribute stands before, or what it stands in. As a bit in a set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Place {
    Fn, Struct, Enum, Const, Static, Trait, Impl, ImplFor, Mod, Use, Type, Macro, /** A call of a macro. */ Call, Foreign,
    Method, TraitMethod, ImplMethod, Owned, OwnedConst, Field, Variant, Param, Generic,
    Let, /** An expression as a statement or the value of a block. */ Value, Loop, Element, Arm, Init, PatternField,
    File, InMod, InFn, InBlock, InOwner,
}
use Place::*;
const fn set(of: &[Place]) -> u64 { let (mut s, mut i) = (0, 0); while i < of.len() { s |= 1 << of[i] as u32; i += 1 } s }
const ITEMS: u64 = set(&[Fn, Struct, Enum, Const, Static, Trait, Impl, ImplFor, Mod, Use, Type, Macro, Call, Foreign, Method, TraitMethod, ImplMethod, Owned, OwnedConst]);
const INNER: u64 = set(&[File, InMod, InFn, InBlock, InOwner]);

/// Attributes before something, not yet judged.
pub(super) struct Given<'a> { from: u32, list: Vec<(u32, u32, Lexer<'a>)> }
/// A part of the text that is not there in the worlds `when`, or, with `is`, that is `true` or `false` in them.
struct Cut { from: u32, to: u32, when: u8, is: Option<u8>, /** Only `test` decides, which the rest of the compiler knows too. */ plain: bool, /** It is all that the attributes stood before. */ whole: bool }
#[derive(Default)]
pub(super) struct Strip { cuts: Vec<Cut>, /** The last call of a macro. */ call: Option<u32>, /** In how many values of constants this is. */ pub constant: u32, /** In how many functions. */ pub inside: u32, /** Something that only this knows. */ needed: bool, wrong: Option<Diag>, /** Errors, if the place is not taken out. */ perhaps: Vec<Diag>, world: u8, /** The worlds in which it is already deprecated. */ old: u8, /** See the function. */ weakens: bool, /** The names of the macros of the file. */ rules: Option<Vec<Vec<u8>>> }

/// The errors to show if there were `before` and then `d`: what Rust does not have either was perhaps said more exactly before.
pub fn clearer(before: Vec<Diag>, d: Diag) -> Vec<Diag> {
    if d.code == "syntax" && !before.is_empty() || before.first().is_some_and(|b| matches!(b.code, "bad-attribute" | "bad-escape") && b.start <= d.end && d.start <= b.end + 2) { before } else { vec![d] }
}
/// An error `syntax` says that `src` cannot be read, and seems to have nothing for this. `features`: of its package. `bare`: take out what is only for tests, which otherwise stays where nothing else depends on it. The text of `src` for one way to build it, and whether that is another one for tests. None if it is `src` itself.
pub fn stripped(src: &str, release: bool, test: bool, features: &[Box<str>], bare: bool) -> Result<Option<(String, bool)>, Diag> { with_features(features, || strip(src, release, test, false, bare)) }
/// The same for a text that macros made.
pub fn stripped_made(src: &str, release: bool, test: bool, features: &[Box<str>], bare: bool) -> Result<Option<(String, bool)>, Diag> { with_features(features, || strip(src, release, test, true, bare)) }
fn strip(src: &str, release: bool, test: bool, made: bool, bare: bool) -> Result<Option<(String, bool)>, Diag> {
    let mut p = Parser::new("", None);
    p.lx = Lexer::new(src, false);
    p.lx.marked = made;
    if src.starts_with('\u{feff}') { p.lx.pos = 3 }
    let rest = &src[p.lx.pos..];
    if rest.starts_with("#!") && !rest[2..].trim_start().starts_with('[') { p.lx.pos += rest.find('\n').unwrap_or(rest.len()) }
    let first = p.lx.pos;
    p.lx.next();
    p.made.checking = true;
    let world = 1u8 << (!release as u8 | (test as u8) << 1);
    p.made.strip = Some(Box::new(Strip { world, weakens: made || weakens(src), ..Strip::default() }));
    // What is too large is said later.
    p.allows = crate::certain::CUT;
    p.whole_file();
    let mut strip = p.made.strip.take().unwrap_or_default();
    if let Some(d) = strip.wrong { return Err(d) }
    strip.needed |= !strip.perhaps.is_empty() || bare && strip.cuts.iter().any(|c| c.plain && c.whole);
    if !strip.needed {
        // What this cannot read has an error that others tell better.
        return match p.diags.into_iter().find(|d| !later(d)) { Some(d) if !made => Err(Diag { code: "syntax", ..d }), _ => Ok(None) }
    }
    if let Some(d) = p.diags.iter().find(|d| !later(d)) {
        let m = if d.code == "syntax" { format!("this is not known where `#[cfg(..)]` or the like must be read: {}", d.message) } else { d.message.clone() };
        return Err(diag(if d.code == "syntax" { "unsupported" } else { d.code }, d.start, d.end, m));
    }
    all_closed(src, first, made)?;
    let apart = strip.cuts.iter().any(|c| !c.plain && { let w = c.is.unwrap_or(c.when); w & 3 != w >> 2 });
    let mut out = src.as_bytes().to_vec();
    let holds = |c: &&Cut| apart || !c.plain || bare && c.whole;
    for c in strip.cuts.iter().filter(holds) {
        if let Some(is) = c.is {
            let word: &[u8] = if is & world != 0 { b"true" } else { b"false" };
            out[c.from as usize..c.to as usize].fill(b' ');
            out[c.from as usize..][..word.len()].copy_from_slice(word);
        }
    }
    let gone: Vec<&Cut> = strip.cuts.iter().filter(holds).filter(|c| c.is.is_none() && c.when & world != 0).collect();
    for c in &gone { for b in &mut out[c.from as usize..c.to as usize] { if !matches!(b, b'\n' | b'\r') { *b = b' ' } } }
    if let Some(d) = strip.perhaps.into_iter().find(|d| !gone.iter().any(|c| c.whole && c.from <= d.start && d.end <= c.to)) { return Err(d) }
    // Columns count characters, and one that is gone may have been more than a byte.
    for c in gone.into_iter().filter(|_| !made) {
        let last = src[c.from as usize..c.to as usize].rsplit('\n').next().unwrap_or("");
        let rest = out[c.to as usize..].split(|b| *b == b'\n').next().unwrap_or(&[]);
        if !last.is_ascii() && !rest.trim_ascii().is_empty() && !rest.trim_ascii().starts_with(b"//") {
            return Err(diag("unsupported", c.from, c.to, "what a `#[cfg(..)]` takes out has letters that are not ASCII before other code in the same line; write that in a line of its own".into()));
        }
    }
    let out = String::from_utf8(out).map_err(|_| diag("internal-error", 0, 0, "a part of a character was taken out".into()))?;
    Ok(Some((out, apart)))
}

/// rustc matches the brackets of a whole file before it knows what `#[cfg(..)]` takes out, and reads the literals. What stays is
/// read again by others, but nobody else sees the rest, or what macros and attributes in it get.
fn all_closed(src: &str, from: usize, made: bool) -> Result<(), Diag> {
    let mut lx = Lexer::new(src, false);
    (lx.pos, lx.marked) = (from, made);
    let mut open: Vec<(u32, T)> = vec![];
    loop {
        lx.next();
        match lx.tok {
            T::LParen => open.push((lx.start, T::RParen)),
            T::LBracket => open.push((lx.start, T::RBracket)),
            T::LBrace => open.push((lx.start, T::RBrace)),
            T::RParen | T::RBracket | T::RBrace if open.last().is_some_and(|o| o.1 == lx.tok) => { open.pop(); }
            T::RParen | T::RBracket | T::RBrace | T::Eof => {
                let Some(&(at, of)) = open.last() else { if lx.tok == T::Eof { return Ok(()) } return Err(crate::macros::unbalanced(&lx, 0, "")) };
                return Err(crate::macros::unbalanced(&lx, at, match of { T::RParen => ")", T::RBracket => "]", _ => "}" }))
            }
            T::Bad => return Err(diag(lx.bad.code, lx.start, lx.end, lx.bad.msg.into())),
            _ => if let Some(d) = super::unreadable(&lx) { return Err(d) },
        }
    }
}

/// Is there an `allow(unsafe_code)` or the like that a `forbid` of the same may stand around, or that a macro may make? If
/// not, neither says anything.
fn weakens(src: &str) -> bool {
    if !src.contains("forbid") { return false }
    let rules = src.contains("macro_rules");
    let mut lx = Lexer::new(src, false);
    let (mut forbidden, mut allowed) = (0, 0);
    lx.next();
    while !matches!(lx.tok, T::Eof | T::Bad) {
        let (name, of) = (text(&lx), crate::item::levels(lx.clone()));
        let strict = matches!(name, b"forbid" | b"deny");
        if name == b"forbid" { forbidden |= if rules && of == 0 { UNSAFES } else { of } }
        else if !strict { allowed |= if rules && lx.tok == T::Ident { crate::item::lint(name) } else { of } }
        lx.next();
        if strict && lx.tok == T::LParen { crate::item::skip_group(&mut lx) }
    }
    forbidden & allowed & UNSAFES != 0
}
/// Pon has no code that these are about.
const UNSAFES: u16 = crate::certain::UNSAFE | crate::certain::UNSAFE_OPS;

/// What a name means, or whether there is a loop around it, does not matter while only the grammar is looked at.
pub(super) fn later(d: &Diag) -> bool {
    matches!(d.code, "unknown-name" | "unknown-type" | "unknown-path" | "unknown-lifetime" | "missing-lifetime" | "duplicate-name" | "ambiguous-type" | "wrong-count"
        | "wrong-argument-count" | "type-mismatch" | "unknown-label" | "jump-needs-label" | "continue-block" | "invalid-assignment" | "reserved-name")
}

/// What is to be done about one attribute.
enum Verdict { /** It says nothing. */ Idle, Kept, Wrong(&'static str) }

/// May the attribute `name` stand there? `lx` is at its name, and behind it if it is `Idle`.
fn judge(lx: &mut Lexer, place: Place, tested: bool, weakens: bool) -> Verdict {
    const NOT_HERE: &str = "this attribute cannot stand here";
    let name = text(lx);
    let at = 1u64 << place as u32;
    let is_in = |of: &[Place]| at & set(of) != 0;
    let lint = crate::item::is_level(name);
    let ok = match name {
        _ if lint => true,
        b"inline" => {
            if is_in(&[Fn, Method, TraitMethod, ImplMethod, InFn]) { return Verdict::Kept }
            is_in(&[Field, Arm, Call, OwnedConst])
        }
        // It moves the places of panics.
        b"track_caller" => { if at & (ITEMS & !set(&[Call, Macro]) | set(&[InFn])) != 0 { return Verdict::Kept } is_in(&[Field, Arm, Call, Macro]) }
        b"test" | b"derive" | b"repr" => return Verdict::Kept,
        b"ignore" | b"should_panic" if tested => return Verdict::Kept,
        b"macro_use" | b"macro_export" if is_in(&[Mod, Macro]) => return Verdict::Kept,
        b"must_use" | b"cold" | b"automatically_derived" | b"ignore" | b"should_panic" | b"macro_use" | b"macro_export" => place != Param,
        b"doc" => place != Param,
        b"deprecated" => !is_in(&[ImplFor, ImplMethod, Loop, Param, Init, PatternField, Generic]) && at & INNER == 0,
        b"non_exhaustive" => is_in(&[Struct, Enum, Macro, Field, Variant]),
        b"clippy" | b"rustfmt" | b"diagnostic" => !is_in(&[Value, Loop, Element]) && at & INNER == 0,
        b"recursion_limit" | b"crate_type" if place == File => true,
        b"no_std" => { if place == File { return Verdict::Kept } place != Param }
        _ => return Verdict::Kept,
    };
    if !ok { return Verdict::Wrong(NOT_HERE) }
    // The rest of the compiler knows what these say where.
    if lint && crate::item::levels(lx.clone()) & (if weakens { !0 } else { !UNSAFES }) != 0 { return Verdict::Kept }
    if crate::item::says_nothing(lx) { Verdict::Idle } else { Verdict::Wrong(if lint { "this attribute is not written as Rust wants it, or it can make a warning of rustc an error, and Pon has no warnings" } else { "this attribute is not written as Rust wants it" }) }
}

impl<'a> Parser<'a> {
    #[inline(always)]
    pub(super) fn strips(&self) -> bool { self.made.strip.is_some() }
    fn strip(&mut self) -> &mut Strip { self.made.strip.get_or_insert_default() }
    #[cold]
    fn refuse(&mut self, from: u32, to: u32, m: &str) {
        let d = diag("unsupported", from, to, m.into());
        let s = self.strip();
        s.needed = true;
        s.wrong.get_or_insert(d);
    }
    /// The same, if it is not in what is taken out.
    fn perhaps(&mut self, from: u32, to: u32, m: &str) { let d = diag("unsupported", from, to, m.into()); self.strip().perhaps.push(d) }
    fn whole_file(&mut self) {
        self.inner_attributes(File);
        while !self.fatal && self.lx.tok != T::Eof { self.an_item_of(super::grammar::Owner::Nobody) }
    }
    /// `#![..]` and `//! ..` at the beginning of `place`.
    pub(super) fn inner_attributes(&mut self, place: Place) {
        while !self.fatal {
            if self.lx.tok == T::InnerDoc { self.lx.next(); continue }
            if self.lx.tok != T::Hash { return }
            let mut next = self.lx.clone();
            next.next();
            if next.tok != T::Not { return }
            let from = self.lx.start;
            self.lx = next;
            let list = self.one_attribute(from).into_iter().collect();
            let live = self.judged(&Given { from, list }, place).0;
            if live != ALWAYS { self.refuse(from, self.lx.prev_end, "`#![cfg(..)]` that takes out all that is around it is not supported here; write `#[cfg(..)]` before that") }
        }
    }
    /// `[..]` of an attribute whose `#` was read. It must be one by its form.
    pub(super) fn one_attribute(&mut self, from: u32) -> Option<(u32, u32, Lexer<'a>)> {
        self.lx.next();
        if self.lx.tok != T::LBracket { self.unexpected("`[`"); return None }
        self.lx.next();
        let inside = self.lx.clone();
        self.meta();
        self.expect(T::RBracket, "`]`");
        Some((from, self.lx.prev_end, inside))
    }
    /// `name`, `a::b = value` or `a::b(..)`, perhaps in `unsafe(..)`.
    fn meta(&mut self) {
        if self.lx.tok == T::OtherKw && text(&self.lx) == b"unsafe" {
            self.lx.next();
            self.expect(T::LParen, "`(`");
            self.meta();
            return self.expect(T::RParen, "`)`");
        }
        self.expect(T::Ident, "a name");
        while self.lx.tok == T::PathSep { self.lx.next(); self.expect(T::Ident, "a name") }
        if self.lx.tok == T::Eq { self.lx.next(); let e = self.expr(0); self.only_conditions(e, false) }
        else if matches!(self.lx.tok, T::LParen | T::LBracket | T::LBrace) { crate::item::skip_group(&mut self.lx) }
    }
    /// Read the attributes that begin here. What this gives is for `settle`, and 0 if there are none: parsing is too hot to
    /// carry a list through it for nothing.
    #[cold]
    pub(super) fn given(&mut self) -> u32 {
        let mut g = Given { from: self.lx.start, list: vec![] };
        while !self.fatal {
            if self.lx.tok == T::OuterDoc { self.lx.next(); continue }
            if self.lx.tok != T::Hash { break }
            let from = self.lx.start;
            g.list.extend(self.one_attribute(from));
            if self.strips() && g.list.last().is_some_and(|(_, _, lx)| matches!(text(lx), b"cfg" | b"cfg_attr") && !is_test(lx)) { self.strip().needed = true }
        }
        if !self.strips() || g.list.is_empty() { return 0 }
        let all = self.given.get_or_insert_default();
        all.push(g);
        all.len() as u32
    }
    /// The same if there are any, for where there mostly are none.
    #[inline(always)]
    pub(super) fn given_here(&mut self) -> u32 {
        if self.lx.tok == T::Hash && self.strips() { self.given() } else { 0 }
    }
    /// The value that begins here, perhaps after attributes. It is one of a list.
    #[cold]
    pub(super) fn given_element(&mut self) -> u32 {
        let g = self.given_here();
        let e = self.expr(0);
        if g != 0 && self.lx.tok == T::Semi { return self.stop_unsupported("stable Rust has no attributes here") }
        if g != 0 { self.settle_value(g, Element, e) }
        e
    }
    /// The statement behind the attributes that begin here, and whether it is the value of the block. None if there is none.
    #[cold]
    pub(super) fn given_statement(&mut self) -> Option<(u32, bool)> {
        let g = self.given();
        if matches!(self.lx.tok, T::RBrace | T::Semi | T::Close | T::Defined | T::Eof) || self.lx.tok == T::Open && self.opens_statements() { return None }
        let (id, is_tail) = self.stmt();
        if g != 0 { self.settle_statement(g, id) }
        Some((id, is_tail))
    }
    /// All that `g` stands before was read now, and is at `place`.
    #[cold]
    pub(super) fn settle(&mut self, g: u32, place: Place) {
        if g == 0 || self.fatal { return }
        let all = self.given.get_or_insert_default();
        all.truncate(g as usize);
        let Some(g) = all.pop() else { return };
        let (live, tests) = self.judged(&g, place);
        let listed = 1u64 << place as u32 & set(&[Field, Variant, Param, Generic, Element, Init, PatternField]) != 0;
        let to = if listed && self.lx.tok == T::Comma { self.lx.end } else { self.lx.prev_end };
        let s = self.strip();
        if live != ALWAYS { s.cuts.push(Cut { from: g.from, to, when: !live & ALWAYS, is: None, plain: false, whole: true }) }
        if tests { s.cuts.push(Cut { from: g.from, to, when: !TESTS & ALWAYS, is: None, plain: true, whole: true }) }
    }
    /// In which worlds is there what these attributes stand before? And is it only there for tests, which is not in the first
    /// answer if the rest of the compiler knows it?
    fn judged(&mut self, g: &Given<'a>, place: Place) -> (u8, bool) {
        let tested = g.list.iter().any(|(_, _, lx)| text(lx) == b"test");
        let (mut live, mut tests) = (ALWAYS, false);
        self.strip().old = 0;
        for (from, to, lx) in &g.list {
            let mut lx = lx.clone();
            let module = self.strip().inside == 0 && (1u64 << place as u32) & (ITEMS & !set(&[TraitMethod, ImplMethod])) != 0;
            if module && text(&lx) == b"cfg" && is_test(&lx) && !(place == Use && self.lx.src[*to as usize..self.lx.prev_end as usize].contains(&b'*')) {
                tests = true;
                self.strip().cuts.push(Cut { from: *from, to: *to, when: ALWAYS, is: None, plain: true, whole: false });
                continue;
            }
            // A test may use what is only there for tests.
            tests |= module && place == Fn && text(&lx) == b"test" && self.lx.src[lx.end as usize] == b']';
            let kept = self.judge_one(&mut lx, ALWAYS, place, tested, &mut live);
            if kept != ALWAYS { self.strip().cuts.push(Cut { from: *from, to: *to, when: !kept & ALWAYS, is: None, plain: false, whole: false }) }
        }
        (live, tests)
    }
    /// One attribute, `lx` being at its name, which is there in the worlds `when`. In which of them does it stay in the text?
    fn judge_one(&mut self, lx: &mut Lexer<'a>, when: u8, place: Place, tested: bool, live: &mut u8) -> u8 {
        let (name, from) = (text(lx), lx.start);
        let own = matches!(name, b"cfg" | b"cfg_attr");
        if !own {
            let known = (crate::item::is_level(name) || matches!(name, b"must_use" | b"doc" | b"deprecated" | b"cold" | b"automatically_derived" | b"non_exhaustive" | b"clippy" | b"rustfmt"))
                && self.strip().inside == 0 && 1u64 << place as u32 & ITEMS != 0
                || (crate::item::is_level(name) || name == b"doc") && matches!(place, File | InMod | InFn | InOwner);
            let weakens = self.strip().weakens;
            return match judge(lx, place, tested, weakens) {
                Verdict::Kept => when,
                // It means something for other crates, see `scan`.
                Verdict::Idle if name == b"non_exhaustive" && matches!(place, Variant | Struct | Enum) => when,
                Verdict::Idle => {
                    let s = self.strip();
                    s.needed |= !known;
                    let twice = s.old & when & s.world != 0;
                    if name == b"deprecated" { s.old |= when }
                    if name == b"deprecated" && twice { self.perhaps(from, lx.end.max(from), "`#[deprecated]` can stand there only once") }
                    0
                }
                Verdict::Wrong(m) => { if when & self.strip().world != 0 { self.perhaps(from, lx.end.max(from), m) } 0 }
            };
        }
        self.strip().needed = true;
        lx.next();
        if lx.tok != T::LParen { self.refuse(from, lx.end.max(from), "expected `(` and a condition"); return 0 }
        lx.next();
        let holds = match condition(lx, 0) { Ok(m) => m, Err(m) => { self.perhaps(from, lx.end.max(from), m); return 0 } };
        if name == b"cfg" {
            if lx.tok == T::Comma { lx.next() }
            if lx.tok != T::RParen { self.refuse(from, lx.end.max(from), "`cfg(..)` has one condition; join several with `all(..)` or `any(..)`") }
            *live &= !when | holds;
            return 0;
        }
        if lx.tok != T::Comma { self.refuse(from, lx.end.max(from), "expected a comma after the condition, and attributes"); return 0 }
        lx.next();
        let head = (from, lx.start);
        let mut stay = None;
        while lx.tok != T::RParen && !self.fatal {
            let start = lx.start;
            // Where it ends, by its form.
            let outer = std::mem::replace(&mut self.lx, lx.clone());
            self.meta();
            let after = std::mem::replace(&mut self.lx, outer);
            if self.fatal { return 0 }
            let kept = self.judge_one(lx, when & holds, place, tested, live);
            *lx = after;
            let end = lx.prev_end;
            if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { self.refuse(from, lx.end, "expected a comma or `)`"); return 0 }
            let to = if lx.tok == T::RParen { lx.start } else { lx.start.max(end) };
            if kept == 0 { self.strip().cuts.push(Cut { from: start, to, when: ALWAYS, is: None, plain: false, whole: false }) }
            else if stay.replace((kept, end)).is_some() { self.refuse(from, lx.end, "only one attribute with a meaning is supported in a `cfg_attr(..)`; write one `cfg_attr(..)` for each"); return 0 }
        }
        let Some((kept, end)) = stay else { return 0 };
        let s = self.strip();
        s.cuts.push(Cut { from: head.0, to: head.1, when: ALWAYS, is: None, plain: false, whole: false });
        s.cuts.push(Cut { from: end, to: lx.end, when: ALWAYS, is: None, plain: false, whole: false });
        kept
    }

    /// The value `e` after attributes: with an operator in it, they would belong to its first part, which is not stable.
    #[cold]
    pub(super) fn settle_value(&mut self, g: u32, place: Place, e: u32) {
        let Some(from) = self.given.as_ref().and_then(|a| a.get((g as usize).wrapping_sub(1))).map(|g| g.from) else { return };
        let n = self.nodes[e as usize];
        if n.flags & PAREN == 0 && matches!(n.kind, K::Bin | K::And | K::Or | K::Assign | K::AssignOp | K::Cast | K::Range | K::Is) {
            return self.refuse(from, self.lx.prev_end, "stable Rust has no attributes before an operator and its values; put it in braces");
        }
        self.settle(g, place)
    }
    /// The first value of a tuple was read. Without it, `(a, b)` would be `(b)`, which is no tuple.
    pub(super) fn is_first_of_tuple(&mut self) {
        let (before, mut lx) = (self.lx.prev_end, self.lx.clone());
        if self.made.strip.as_ref().and_then(|s| s.cuts.last()).is_none_or(|c| c.to != lx.end) { return }
        // How many values are there anyway?
        let (mut depth, mut sure, mut begins) = (0u32, 0, false);
        while !matches!(lx.tok, T::Eof | T::Bad) && (depth > 0 || lx.tok != T::RParen) {
            sure += (begins && lx.tok != T::Hash) as u32;
            begins = depth == 0 && lx.tok == T::Comma;
            match lx.tok { T::LParen | T::LBracket | T::LBrace => depth += 1, T::RParen | T::RBracket | T::RBrace => depth = depth.saturating_sub(1), _ => {} }
            lx.next();
        }
        if sure < 2 && self.lx.src[lx.prev_end as usize - 1] != b',' { self.refuse(before, lx.end, "write a comma behind the last value of a tuple whose first one can be taken out") }
    }
    /// A statement in a block, or an item in it.
    #[cold]
    pub(super) fn settle_statement(&mut self, g: u32, e: u32) {
        let n = self.nodes[e as usize];
        let place = match n.kind {
            K::Let | K::Bind => Let,
            K::While | K::For | K::Loop | K::If | K::Match | K::Block => Loop,
            _ if self.made.strip.as_ref().is_some_and(|s| s.call == Some(e)) => Call,
            _ => Value,
        };
        self.settle_value(g, place, e)
    }

    /// From the `!` of a macro to the end of what it gets.
    #[cold]
    pub(super) fn skip_given(&mut self) {
        self.lx.next();
        if matches!(self.lx.tok, T::LParen | T::LBracket | T::LBrace) { crate::item::skip_group(&mut self.lx) } else { self.unexpected("`(`, `[` or `{`"); }
    }
    /// A call of a macro, from its `!`. What it gets is for the macro to read.
    #[cold]
    pub(super) fn passed_over(&mut self, start: u32, name_at: u32) -> u32 {
        let name = self.src(name_at, self.lx.prev_end);
        let name = [&b"std::"[..], b"core::"].iter().find_map(|p| name.strip_prefix(*p)).unwrap_or(name);
        let from = self.lx.start as usize;
        self.lx.next();
        if !matches!(self.lx.tok, T::LParen | T::LBracket | T::LBrace) { return self.unexpected("`(`, `[` or `{`") }
        let mut lx = self.lx.clone();
        crate::item::skip_group(&mut self.lx);
        let end = self.lx.prev_end;
        if name == b"cfg" { self.holds(&mut lx, start, end) }
        else if [&b"println"[..], b"print", b"eprintln", b"eprint", b"format", b"write", b"writeln", b"panic", b"todo", b"unimplemented", b"unreachable", b"assert", b"debug_assert", b"assert_eq", b"assert_ne", b"debug_assert_eq", b"debug_assert_ne", b"vec", b"format_args"].contains(&name)
            && self.lx.src[from..end as usize].windows(3).any(|w| matches!(w, [b'#', ..] | b"cfg")) && !self.defines(name) {
            // These get values.
            self.lx = lx;
            let cond = std::mem::replace(&mut self.in_cond, false);
            let (before, mut values) = (self.strip().cuts.len(), 0);
            let closing = match self.lx.tok { T::LParen => T::RParen, T::LBracket => T::RBracket, _ => T::RBrace };
            self.lx.next();
            while !self.fatal && self.lx.tok != closing {
                let given = if name == b"vec" { self.given_here() } else { 0 };
                let mut next = self.lx.clone();
                next.next();
                if self.lx.tok != T::Str && next.tok == T::Eq { (self.lx = next, self.lx.next()).1 }
                let e = self.expr(0);
                self.settle_value(given, Element, e);
                values += 1;
                if self.lx.tok != closing && !(self.lx.tok == T::Comma || self.lx.tok == T::Semi && name == b"vec") { self.unexpected("`,` or the end of the list"); }
                if self.lx.tok != closing { self.lx.next() }
            }
            self.lx.next();
            self.in_cond = cond;
            // Its message has the text of the condition.
            if values == 1 && name.ends_with(b"assert") { self.strip().cuts.truncate(before) }
        }
        let e = self.err(start, end);
        self.strip().call = Some(e);
        e
    }
    /// Is there a macro of this name in the file?
    fn defines(&mut self, name: &[u8]) -> bool {
        const RULES: &[u8] = b"macro_rules!";
        let src = self.lx.src;
        self.strip().rules.get_or_insert_with(|| {
            let behind = (0..src.len()).filter(|i| src[*i..].starts_with(RULES)).map(|i| src[i + RULES.len()..].trim_ascii_start());
            behind.map(|r| r[..r.iter().position(|c| !lex::is_ident(*c)).unwrap_or(r.len())].to_vec()).collect()
        }).iter().any(|n| n == name)
    }
    /// `cfg!(..)` from its bracket: its value, where only this can say it.
    fn holds(&mut self, lx: &mut Lexer, from: u32, to: u32) {
        lx.next();
        crate::cfg::found();
        let Ok(is) = condition(lx, 0) else { return };
        let features = crate::cfg::found();
        if lx.tok == T::Comma { lx.next() }
        if lx.end != to || self.defines(b"cfg") { return }
        let s = self.strip();
        if !features && is & 3 == is >> 2 && (s.constant == 0 || matches!(is, 0 | ALWAYS)) { return }
        s.needed = true;
        s.cuts.push(Cut { from, to, when: 0, is: Some(is), plain: false, whole: false });
    }
    /// `name! ..` or `macro_rules! name ..` as an item.
    pub(super) fn macro_item(&mut self) -> Place {
        let mut at = self.lx.start;
        if self.lx.tok == T::PathSep { self.lx.next() }
        loop {
            if !matches!(self.lx.tok, T::Ident | T::Up | T::SelfValue) { self.unexpected("an item"); return Call }
            at = at.max(self.lx.start);
            self.lx.next();
            if self.lx.tok != T::PathSep { break }
            self.lx.next();
        }
        if self.lx.tok != T::Not { self.unexpected("an item"); return Call }
        let defines = self.src(at, self.lx.prev_end) == b"macro_rules";
        self.lx.next();
        if defines { self.expect(T::Ident, "a name") }
        let braces = self.lx.tok == T::LBrace;
        if !braces && !matches!(self.lx.tok, T::LParen | T::LBracket) { self.unexpected("`(`, `[` or `{`"); return Call }
        crate::item::skip_group(&mut self.lx);
        if !braces { self.expect(T::Semi, "`;`") }
        if defines { Macro } else { Call }
    }
    /// Does a `macro_rules!` begin here?
    pub(super) fn begins_rules(&self) -> bool { self.lx.tok == T::Ident && text(&self.lx) == b"macro_rules" && self.lx.ahead().first() == Some(&b'!') }
    /// `unsafe { .. }`, which only what is taken out may have.
    #[inline]
    pub(super) fn is_unsafe_block(&self) -> bool { self.lx.tok == T::OtherKw && self.strips() && text(&self.lx) == b"unsafe" && self.lx.ahead().first() == Some(&b'{') }
}
/// Is it `cfg(test)`, `lx` being at the name?
fn is_test(lx: &Lexer) -> bool {
    let mut lx = lx.clone();
    [T::LParen, T::Ident, T::RParen, T::RBracket].iter().all(|t| { lx.next(); lx.tok == *t && (*t != T::Ident || text(&lx) == b"test") })
}
