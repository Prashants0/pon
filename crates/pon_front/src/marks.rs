//! How the output of macros is stored: as tokens in the text of the file, where
//! each stands as it is written, apart from the one before it. What a token has
//! beyond its text is in marks before it, made of bytes that no token begins with:
//!
//! * `CONTEXT` and digits: the context of the name, label or text that follows.
//!   Without one, it was written in the file, or in no local's sight.
//! * `OPEN`, a digit for the `Group`, tokens, `CLOSE`: a group without brackets.
//! * `FILE`, before and after a token in what a macro made: it was written in the file. Digits after the first one say
//!   where, if the tokens of the file have another order there. A single digit, and nothing after the token: that is what
//!   a `$x:ident` was, which stands in the macro for an expression that begins there.
//! * `DEFINED`, pairs of contexts, `;`: in a function, where a macro was defined. A name
//!   with the first context of a pair that nothing after this binds means what one
//!   with the second context means here.
//!
//! So whatever is cut out of the text (a body, a constant, the length of an array)
//! keeps all of that. Bytes of the same values in strings, characters and comments
//! are inside of a token and never looked at.
//!
//! Whoever looks at the text without the lexer must know this:
//!
//! * `scan::skip_body`, `begins_item`, `begins_statement`, `block_around` and
//!   `why_unclosed` take marks for blanks, as they do with every byte up to a space.
//! * Look-ahead goes through `Lexer::ahead`, which steps over them.
//! * One token, by `item::text` or `Parser::src`, has none in it (checked in debug builds).
//! * `Parser::raw` gives all bytes. Who uses it looks for one that is no mark, or compares.
//! * Several tokens, by `Parser::piece` or `written::path`: they are left out.
//! * What is read again as tokens (`Body`, `Fixed`, `ConstValue::Text`, `Len::Text`) keeps them.
//! * Messages and fixes: `macros::Map::report` leaves them out.
use std::borrow::Cow;

pub const CONTEXT: u8 = 1;
pub const OPEN: u8 = 2;
pub const CLOSE: u8 = 3;
pub const DEFINED: u8 = 4;
pub const FILE: u8 = 5;
/// Digits of base 16 are the bytes from this one on.
const DIGITS: u8 = 0x10;

pub fn is_digit(c: u8) -> bool { c & 0xF0 == DIGITS }
pub fn is_mark(c: u8) -> bool { matches!(c, CONTEXT..=FILE) || is_digit(c) }

/// What a group is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Group {
    Expr,
    /// `$x:literal`, perhaps with a `-`.
    Literal,
    Type, Path, Pattern, Block, Statement,
    /// What a call became that is no statement of its own.
    Call,
    /// The same with a `;` after it, which makes it one.
    Calls,
    /// The same for a call in braces, unless `.` or `?` goes on with its value.
    Braces,
}
const GROUPS: [Group; 10] = [Group::Expr, Group::Literal, Group::Type, Group::Path, Group::Pattern, Group::Block, Group::Statement, Group::Call, Group::Calls, Group::Braces];

/// Added to the last three for a call that stands in the file, not in what another one became.
const OUTER: u8 = 3;

/// The group that a token `Open` begins.
pub fn group(token: &[u8]) -> Group { token.get(1).and_then(|c| { let c = c & 15; GROUPS.get(if c < GROUPS.len() as u8 { c } else { c - OUTER } as usize) }).copied().unwrap_or(Group::Call) }
pub fn is_outer(token: &[u8]) -> bool { token.get(1).is_some_and(|c| c & 15 >= GROUPS.len() as u8) }
pub fn open(out: &mut String, g: Group) { out.push(OPEN as char); out.push((DIGITS + g as u8) as char) }
pub fn open_outer(out: &mut String, g: Group) { out.push(OPEN as char); out.push((DIGITS + g as u8 + OUTER) as char) }
pub fn close(out: &mut String) { out.push(CLOSE as char) }

/// Add a token as it is written. A blank keeps it apart from the one before, but not in `a::b`, which some look up as it stands.
pub fn token(out: &mut String, text: &str) {
    let word = |c: Option<char>| c.is_some_and(|c| c == '_' || c.is_ascii_alphanumeric());
    let path = text == "::" && word(out.chars().next_back()) || word(text.chars().next()) && out.ends_with("::");
    if !path && !out.is_empty() && !out.ends_with(|c: char| c.is_ascii_control()) { out.push(' ') }
    out.push_str(text);
}

fn number(out: &mut String, n: u32) {
    let first = (n.max(1).ilog2() / 4) as i32;
    for i in (0..=first).rev() { out.push((DIGITS + (n >> (4 * i) & 15) as u8) as char) }
}
/// Say that what comes next has this context.
pub fn context(out: &mut String, n: u32) { if n != 0 { out.push(CONTEXT as char); number(out, n) } }
pub fn file(out: &mut String) { out.push(FILE as char) }
pub fn file_at(out: &mut String, at: u32) { file(out); number(out, at + 16) }
pub fn name_of_file(out: &mut String) { file(out); out.push(DIGITS as char) }
pub fn defined(out: &mut String, pairs: &[(u32, u32)]) {
    out.push(DEFINED as char);
    for p in pairs { for n in [p.0, p.1] { number(out, n); out.push(CONTEXT as char) } }
    out.push(';');
}
/// The pairs of a token `Defined`.
pub fn pairs(token: &[u8]) -> Vec<(u32, u32)> {
    let value = |s: &[u8]| s.iter().fold(0, |n, c| n << 4 | (c & 15) as u32);
    let all: Vec<u32> = token.get(1..).unwrap_or(&[]).split(|c| *c == CONTEXT).filter(|s| !s.is_empty()).map(value).collect();
    all.chunks_exact(2).map(|p| (p[0], p[1])).collect()
}

/// The context of the token at `at`.
#[inline]
pub fn context_of(s: &[u8], at: u32) -> u32 {
    let at = at as usize;
    if at == 0 || !is_digit(s[at - 1]) { return 0 }
    read_back(s, at)
}
#[cold]
fn read_back(s: &[u8], at: usize) -> u32 {
    let n = s[..at].iter().rev().take_while(|c| is_digit(**c)).count();
    // After `OPEN` it is a group.
    if at == n || s[at - n - 1] != CONTEXT { return 0 }
    s[at - n..at].iter().fold(0, |n, c| n << 4 | (c & 15) as u32)
}

/// Was the token at `at`, in what a macro made, written in the file?
pub fn in_file(s: &[u8], at: u32) -> bool { matches!(origin(s, at), Some((0 | 2.., _))) }
/// The same for a name on its own, which a `$x:ident` can be.
pub fn name_in_file(s: &[u8], at: u32) -> bool { origin(s, at).is_some() }
/// If it was a `$x:ident`: the mark before it, which stands for the `$x`.
pub fn variable(s: &[u8], at: u32) -> Option<u32> { matches!(origin(s, at), Some((1, _))).then(|| at - 2) }
/// Where it was, to compare it with others.
pub fn order(s: &[u8], at: u32) -> u32 { origin(s, at).map_or(0, |o| o.1) }
/// The digits after the `FILE` before it.
fn origin(s: &[u8], at: u32) -> Option<(usize, u32)> {
    let before = &s[..at as usize];
    let n = before.iter().rev().take_while(|c| is_digit(**c)).count();
    let (rest, digits) = before.split_at(before.len() - n);
    (rest.last() == Some(&FILE)).then(|| (n, digits.iter().fold(0, |n, c| n << 4 | (c & 15) as u32)))
}
/// The same for the token that ends at `end`.
pub fn ends_in_file(s: &[u8], end: u32) -> bool { s.get(end as usize) == Some(&FILE) }

/// The next token in a text that begins with a mark, as `Lexer::ahead` gives it.
#[cold]
pub fn skip(s: &[u8]) -> &[u8] {
    match s[0] {
        CONTEXT => { let n = s[1..].iter().take_while(|c| is_digit(**c)).count(); &s[1 + n..] }
        CLOSE => b")",
        FILE => { let s = &s[1 + s[1..].iter().take_while(|c| is_digit(**c)).count()..]; match s.first() { Some(c) if *c < b' ' => skip(s), _ => s.trim_ascii_start() } }
        _ => s,
    }
}

/// A literal or name without the groups around it. Other tokens stay as they are.
pub fn bare(s: &[u8]) -> &[u8] {
    if s.first() != Some(&OPEN) || s.last() != Some(&CLOSE) { return s }
    let inside = |c: u8| c == b'_' || c == b'.' || c.is_ascii_alphanumeric() || c.is_ascii_whitespace();
    let from = s.iter().position(|c| !is_mark(*c)).unwrap_or(0);
    let to = s.iter().rposition(|c| !is_mark(*c)).map_or(0, |i| i + 1);
    let t = s.get(from..to).unwrap_or(s).trim_ascii();
    if t.iter().enumerate().all(|(i, c)| inside(*c) || i == 0 && *c == b'-') && !t.is_empty() { t } else { s }
}

/// Are there marks that are not in a text or character?
pub fn between(s: &[u8]) -> bool {
    s.iter().any(|c| is_mark(*c)) && plain(s) != s
}

/// Some tokens as someone would write them.
pub fn plain(s: &[u8]) -> Cow<'_, [u8]> {
    if !s.iter().any(|c| is_mark(*c)) { return s.into() }
    let Ok(text) = std::str::from_utf8(s) else { return s.into() };
    let (mut lx, mut out, mut end) = (crate::lex::Lexer::new(text, false), Vec::with_capacity(s.len()), None);
    loop {
        lx.next();
        match lx.tok {
            crate::lex::T::Eof => return out.into(),
            // It would be no tokens then.
            crate::lex::T::Bad => return s.iter().copied().filter(|c| !is_mark(*c)).collect::<Vec<u8>>().into(),
            crate::lex::T::Open | crate::lex::T::Close | crate::lex::T::Defined => {}
            _ => {
                if end.is_some_and(|e| e < lx.start) { out.push(b' ') }
                out.extend_from_slice(&s[lx.start as usize..lx.end as usize]);
                end = Some(lx.end);
            }
        }
    }
}
