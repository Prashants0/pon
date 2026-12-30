//! Programs of several files. Their texts stand one after another in one text, with a newline between them, so
//! that a position tells the file too. `mod name;` is then an inline module that is read from another place.
use crate::item::{self, text};
use crate::lex::{Lexer, T};
use pon_ir::Diag;
pub use crate::modules::CRATE;

/// Where the text of each file stands, that of the program first, and which of them each `mod name;` means: the place
/// of the name, and a file. `wrong`: why there is none for a name, or what is wrong with that file. Both go by the place of
/// the name. With an empty `list` it is one file, and all of the text.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Parts { pub list: Vec<(u32, u32)>, pub mods: Vec<(u32, u32)>, pub wrong: Vec<(u32, Diag)>, /** Of each file, whether macros made something in it; empty if they made nothing. */ pub made: Vec<bool>, /** The other crates, if there are any. */ pub crates: Crates }
/// The crates of a program. `names`: for that of its first file and then for each of `others`, what the others are called in it, and
/// which of `others` that is. `others`: how each is called in the names of its items, see `modules::CRATE`, and its first file.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Crates { pub names: Vec<Vec<(Box<str>, u16)>>, pub others: Vec<(Box<str>, u32)> }
impl Parts {
    /// All of a text is one file.
    pub const ONE: Parts = Parts { list: vec![], mods: vec![], wrong: vec![], made: vec![], crates: Crates { names: vec![], others: vec![] } };
    /// The file that a position stands in.
    pub fn file(&self, at: u32) -> usize { self.list.partition_point(|p| p.0 <= at).saturating_sub(1) }
    /// Where that begins.
    pub fn start(&self, file: usize) -> u32 { self.list.get(file).map_or(0, |p| p.0) }
    /// All that belongs to it, as a range in the text.
    pub fn range(&self, file: usize, text: &str) -> std::ops::Range<usize> { self.list.get(file).map_or(0..text.len(), |p| p.0 as usize..p.1 as usize) }
}

/// `mod name;` in a file: the name and where it stands, and the inline modules around it.
#[derive(PartialEq, Eq, Debug)]
pub struct Ask { pub at: (u32, u32), pub name: Box<str>, pub inside: Vec<Box<str>> }

/// At the first token of a file. `made`: there can be marks of macros in it.
pub(crate) fn begin(src: &str, at: usize, made: bool) -> Lexer<'_> {
    let mut lx = Lexer::new(src, false);
    lx.marked = made;
    lx.pos = at;
    let bytes = src.as_bytes();
    if bytes[lx.pos..].starts_with(b"\xEF\xBB\xBF") { lx.pos += 3 }
    let rest = &bytes[lx.pos..];
    if rest.starts_with(b"#!") && !rest[2..].trim_ascii_start().starts_with(b"[") { lx.pos += rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len()) }
    lx.next();
    while lx.tok == T::InnerDoc { lx.next() }
    lx
}

/// Could there be a `mod name;` in it? This goes by the text, which may be a comment.
fn may_ask(src: &str) -> bool {
    const STEP: usize = 128;
    let b = src.as_bytes();
    let word = |c: u8| c == b'_' || c.is_ascii_alphanumeric() || c >= 0x80;
    let asks = |i: usize| {
        if i > 0 && word(b[i - 1]) || b.get(i + 3).is_none_or(|&c| word(c)) { return false }
        let rest = src[i + 3..].trim_start();
        let after = rest.trim_start_matches(|c: char| c == '_' || c.is_alphanumeric()).trim_start();
        // A comment can stand between any two of them.
        after.starts_with([';', '/'])
    };
    // Every program is searched, so this is a loop that takes many bytes at a time. It is 0 where `m` and `d` stand right.
    let mut from = 0;
    while let Some(part) = b.get(from..from + STEP + 2) {
        let (one, three): (&[u8; STEP], &[u8; STEP]) = (part[..STEP].try_into().unwrap(), part[2..].try_into().unwrap());
        let mut least = u8::MAX;
        for i in 0..STEP { least = least.min((one[i] ^ b'm') | (three[i] ^ b'd')) }
        if least == 0 && (from..from + STEP).any(|i| b[i..].starts_with(b"mod") && asks(i)) { return true }
        from += STEP;
    }
    (from..b.len()).any(|i| b[i..].starts_with(b"mod") && asks(i))
}

/// The files that this one wants to have. What else is wrong with it is for the scanner to say.
pub fn asks(src: &str) -> Vec<Ask> {
    let mut all = vec![];
    if !may_ask(src) { return all }
    let (mut lx, mut inside, mut skipped) = (begin(src, 0, true), Vec::<Box<str>>::new(), vec![]);
    loop {
        match lx.tok {
            T::Eof | T::Bad => return all,
            T::RBrace => { inside.pop(); }
            T::LBrace => {
                skipped.clear();
                let (Some(end), lines) = crate::scan::skip_body(lx.src, lx.end as usize, &mut skipped) else { return all };
                (lx.pos, lx.nl) = (end, lx.nl + lines);
            }
            T::LParen | T::LBracket => { item::skip_group(&mut lx); continue }
            T::ItemKw if text(&lx) == b"mod" => {
                lx.next();
                if lx.tok != T::Ident { continue }
                let at = (lx.start, lx.end);
                lx.next();
                if lx.tok == T::Semi { all.push(Ask { at, name: src[at.0 as usize..at.1 as usize].into(), inside: inside.clone() }) }
                else if lx.tok == T::LBrace { inside.push(src[at.0 as usize..at.1 as usize].into()) }
                else { continue }
            }
            _ => {}
        }
        lx.next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_file_asks_for() {
        let of = |s: &str| asks(s).into_iter().map(|a| { assert_eq!(s[a.at.0 as usize..a.at.1 as usize], *a.name); [&a.inside.concat(), "/", &a.name].concat() }).collect::<Vec<_>>();
        assert_eq!(of("mod a; pub mod b ; pub(crate) mod /* x */ c /* ; */ ; #[cfg(test)] mod t;"), ["/a", "/b", "/c", "/t"]);
        assert_eq!(of("mod x { mod a; fn f() { if x { } } mod y { mod b; } mod c; } mod d;"), ["x/a", "xy/b", "x/c", "/d"]);
        assert_eq!(of("// mod a;\n/* mod b; */ const X: &str = \"mod c;\"; fn f() { mod d; } #[doc = \"mod e;\"] struct S { x: i32 } mod f;"), ["/f"]);
        assert_eq!(of("\u{feff}#!/bin/pon mod a;\nmod b;"), ["/b"]);
        for n in 0..300 { for m in [0, 1, 150] { assert!(may_ask(&format!("{}mod a;{}", " ".repeat(n), " ".repeat(m))), "{n} {m}") } }
        assert!(!may_ask("mod a { } fn model() { } struct amod; modern;") && of("mod a {").is_empty() && of("mod").is_empty());
    }
    #[test]
    fn places() {
        let p = Parts { list: vec![(0, 10), (11, 11), (12, 20)], mods: vec![(4, 2), (12, 1)], ..Parts::ONE };
        assert_eq!([0, 10, 11, 12, 20, 99].map(|a| p.file(a)), [0, 0, 1, 2, 2, 2]);
        assert_eq!((Parts::default().file(7), Parts::default().start(0)), (0, 0));
    }
}
