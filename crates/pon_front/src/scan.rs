//! Finding items quickly: declarations are parsed, bodies are skipped 64 bytes at a time.
use crate::item::{self, Attrs, ConstAt, Header, Start};
use crate::lex::{self, Lexer, T};
use crate::{Item, Prim, Sig, Type, diag};
use pon_ir::{Diag, Fix};

/// Where a skipped body ended, and how many newlines it held.
type Skipped = (Option<usize>, u32);

/// Skip to just after the `}` matching an already consumed `{`.
pub fn skip_body(s: &[u8], pos: usize) -> Skipped {
    #[cfg(target_arch = "aarch64")]
    return neon::skip(s, pos);
    #[cfg(not(target_arch = "aarch64"))]
    skip_scalar(s, pos, 1, 0)
}

pub(crate) fn skip_scalar(s: &[u8], mut pos: usize, mut depth: u32, mut lines: u32) -> Skipped {
    while pos < s.len() {
        match s[pos] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 { return (Some(pos + 1), lines) }
            }
            b'\n' => lines += 1,
            b'"' | b'\'' | b'/' => {
                if let Some((p, n)) = skip_special(s, pos) {
                    pos = p;
                    lines += n;
                    continue;
                }
            }
            _ => {}
        }
        pos += 1;
    }
    (None, lines)
}

/// Skip a comment, string or character literal at `p`: the end and the newlines
/// inside. None if the byte is just an operator or a label.
fn skip_special(s: &[u8], p: usize) -> Option<(usize, u32)> {
    let mut n = 0;
    let mut q = p + 1;
    match s[p] {
        b'/' => match s.get(q)? {
            b'/' => {
                while q < s.len() && s[q] != b'\n' { q += 1 }
            }
            b'*' => {
                q += 1;
                let mut depth = 1;
                while q < s.len() && depth > 0 {
                    match (s[q], s.get(q + 1)) {
                        (b'/', Some(b'*')) => { depth += 1; q += 1 }
                        (b'*', Some(b'/')) => { depth -= 1; q += 1 }
                        (b'\n', _) => n += 1,
                        _ => {}
                    }
                    q += 1;
                }
            }
            _ => return None,
        },
        b'\'' => q = lex::char_literal_end(s, p)?,
        _ => {
            // Is this the start of a raw string: r"", r#""#, br"", cr""?
            let mut i = p;
            while i > 0 && s[i - 1] == b'#' { i -= 1 }
            let hashes = p - i;
            let mut w = i;
            while w > 0 && lex::is_ident(s[w - 1]) { w -= 1 }
            if matches!(&s[w..i], b"r" | b"br" | b"cr") {
                while q < s.len() {
                    if s[q] == b'\n' { n += 1 }
                    q += 1;
                    if s[q - 1] == b'"' && s[q..].iter().take_while(|&&c| c == b'#').take(hashes).count() == hashes {
                        q += hashes;
                        break;
                    }
                }
            } else {
                while q < s.len() {
                    match s[q] {
                        b'"' => { q += 1; break }
                        b'\n' => n += 1,
                        b'\\' => {
                            q += 1;
                            if s.get(q) == Some(&b'\n') { n += 1 }
                        }
                        _ => {}
                    }
                    q += 1;
                }
            }
        }
    }
    Some((q.min(s.len()), n))
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::*;

    /// Bit masks over 64 bytes: (one of `{}"'/`, newline).
    #[inline(always)]
    fn classify(b: &[u8; 64]) -> (u64, u64) {
        // A byte's class is LOW[low nibble] & HIGH[high nibble]:
        // 1 for `"` `'` `/`, 2 for braces, 4 for newline.
        const LOW: [u8; 16] = [0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 4, 2, 0, 2, 0, 1];
        const HIGH: [u8; 16] = [4, 0, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0];
        const BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
        // SAFETY: NEON is always present on aarch64, and every load is within `b`.
        unsafe {
            let (low, high, bits) = (vld1q_u8(LOW.as_ptr()), vld1q_u8(HIGH.as_ptr()), vld1q_u8(BITS.as_ptr()));
            let class = |i: usize| {
                let v = vld1q_u8(b.as_ptr().add(i));
                vandq_u8(vqtbl1q_u8(low, vandq_u8(v, vdupq_n_u8(15))), vqtbl1q_u8(high, vshrq_n_u8::<4>(v)))
            };
            let c = [class(0), class(16), class(32), class(48)];
            let mask = |want: u8| {
                let m = |i: usize| vandq_u8(vtstq_u8(c[i], vdupq_n_u8(want)), bits);
                let a = vpaddq_u8(m(0), m(1));
                let b = vpaddq_u8(m(2), m(3));
                let c = vpaddq_u8(a, b);
                vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(c, c)))
            };
            (mask(3), mask(4))
        }
    }

    pub fn skip(s: &[u8], mut pos: usize) -> super::Skipped {
        let (mut depth, mut lines) = (1u32, 0u32);
        'chunk: while let Some(b) = s.get(pos..).and_then(|r| r.first_chunk::<64>()) {
            let (mut special, newlines) = classify(b);
            while special != 0 {
                let i = special.trailing_zeros() as usize;
                special &= special - 1;
                match b[i] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return (Some(pos + i + 1), lines + (newlines & ((1 << i) - 1)).count_ones());
                        }
                    }
                    _ => if let Some((p, n)) = super::skip_special(s, pos + i) {
                        lines += (newlines & ((1 << i) - 1)).count_ones() + n;
                        pos = p;
                        continue 'chunk;
                    },
                }
            }
            lines += newlines.count_ones();
            pos += 64;
        }
        super::skip_scalar(s, pos, depth, lines)
    }
}

/// Open-addressing set of item indexes, to find duplicate names.
struct Names { slots: Vec<u32>, mask: usize }
impl Names {
    fn new(n: usize) -> Self {
        let cap = (n * 2).next_power_of_two().max(16);
        Names { slots: vec![0; cap], mask: cap - 1 }
    }
    /// Returns an earlier item with the same name, or records this one.
    fn insert(&mut self, items: &[Item], name: &[u8], hash: u32) -> Option<usize> {
        if (items.len() + 1) * 4 > self.slots.len() * 3 {
            let mut bigger = Names::new(self.slots.len());
            for (i, it) in items.iter().enumerate() {
                let mut h = lex::hash(it.name.as_bytes()) as usize & bigger.mask;
                while bigger.slots[h] != 0 { h = (h + 1) & bigger.mask }
                bigger.slots[h] = i as u32 + 1;
            }
            *self = bigger;
        }
        let free = match self.find(items, name, hash) { Ok(i) => return Some(i), Err(free) => free };
        self.slots[free] = items.len() as u32 + 1;
        None
    }
    /// The item with this name, or the slot where it would go.
    fn find(&self, items: &[Item], name: &[u8], hash: u32) -> Result<usize, usize> {
        let mut h = hash as usize & self.mask;
        while self.slots[h] != 0 {
            let i = self.slots[h] as usize - 1;
            if items[i].name.as_bytes() == name { return Ok(i) }
            h = (h + 1) & self.mask;
        }
        Err(h)
    }
}

struct Scanner<'a> {
    src: &'a str,
    lx: Lexer<'a>,
    items: Vec<Item>,
    names: Names,
    diags: Vec<Diag>,
    /// Types with an `impl` block, and where it names them.
    impls: Vec<(u32, u32)>,
}

pub fn scan(src: &str) -> Result<Vec<Item>, Vec<Diag>> {
    if src.len() > i32::MAX as usize {
        return Err(vec![diag("file-too-large", 0, 0, "files over 2 GB are not supported".into())]);
    }
    let bytes = src.as_bytes();
    let mut lx = Lexer::new(src, false);
    if bytes.starts_with(b"\xEF\xBB\xBF") { lx.pos = 3 }
    let rest = &bytes[lx.pos..];
    if rest.starts_with(b"#!") && !rest[2..].trim_ascii_start().starts_with(b"[") {
        lx.pos += rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
    }
    lx.next();
    while lx.tok == T::InnerDoc { lx.next() }
    let n = src.len() / 256 + 4;
    let mut s = Scanner { src, lx, items: Vec::with_capacity(n), names: Names::new(n), diags: vec![], impls: vec![] };
    s.items(None);
    if s.diags.is_empty() { s.check_impls() }
    if s.diags.is_empty() { Ok(s.items) } else { Err(s.diags) }
}

impl Scanner<'_> {
    /// Read items to the end of the file or, in the `impl` block of `owner`, to
    /// its `}`. False if an error left the lexer outside of that block.
    fn items(&mut self, owner: Option<&str>) -> bool {
        // A doc comment or attribute still waiting for its item.
        let mut waiting: Option<(u32, u32)> = None;
        while self.diags.len() < crate::MAX_DIAGS {
            while self.lx.tok == T::OuterDoc {
                waiting = Some((self.lx.start, self.lx.end));
                self.lx.next();
            }
            let start = self.lx.start;
            let mut attrs = Attrs::default();
            let mut bad_attr = false;
            while matches!(self.lx.tok, T::Hash | T::OuterDoc) {
                waiting = Some((self.lx.start, self.lx.end));
                if self.lx.tok == T::OuterDoc { self.lx.next(); continue }
                bad_attr |= !item::attribute(&mut self.lx, &mut self.diags, &mut attrs);
            }
            if self.lx.tok == T::Eof || owner.is_some() && self.lx.tok == T::RBrace {
                if let (Some((s, e)), false) = (waiting, bad_attr) {
                    self.diags.push(diag("expected-item", s, e, "expected an item after this".into()));
                }
                return true;
            }
            waiting = None;
            let before = self.diags.len();
            let mut line = 0;
            let Some(kind) = item::item_start(&mut self.lx, &mut self.diags, &mut line, owner.is_some()) else {
                if owner.is_some() { self.recover(); return false }
                recover_item(&mut self.lx);
                continue;
            };
            if kind != Start::Fn && (attrs.test || attrs.inline) {
                self.diags.push(diag("bad-attribute", start, start + 1, "`#[test]` and `#[inline]` belong on functions".into()));
            }
            if let (false, Some((s, e))) = (matches!(kind, Start::Struct | Start::Enum), attrs.derive) {
                self.diags.push(diag("bad-attribute", s, e, "only structs and enums can derive traits".into()));
            }
            let found = match kind {
                Start::Fn => self.function(owner, attrs, before),
                Start::Struct | Start::Enum => {
                    let mut name = (0, 0);
                    item::struct_decl(&mut self.lx, &mut self.diags, kind == Start::Enum, attrs.traits, &mut name, &mut vec![]).map(|s| (name, 0, Sig::Struct(s)))
                }
                Start::Const => {
                    let mut at = ConstAt::default();
                    item::const_decl(&mut self.lx, &mut self.diags, owner, &mut at).map(|c| (at.name, at.hash, Sig::Const(c)))
                }
                Start::Impl => {
                    if self.impl_block() { continue }
                    None
                }
            };
            let Some((name, hash, sig)) = found else {
                self.recover();
                if owner.is_some() { return false }
                continue;
            };
            if self.diags.len() == before && !bad_attr {
                self.add(owner, name, hash, sig, (start, self.lx.prev_end), line, attrs.test);
            }
        }
        true
    }

    fn recover(&mut self) { recover(&mut self.lx) }

    /// The rest of a function. `before`: how many errors there were before it.
    fn function(&mut self, owner: Option<&str>, attrs: Attrs, before: usize) -> Option<((u32, u32), u32, Sig)> {
        let lx = &mut self.lx;
        let mut h = Header::default();
        item::header(lx, &mut self.diags, &mut h, owner);
        // After a header error, look for the body so that scanning can go on.
        while self.diags.len() > before && !matches!(lx.tok, T::LBrace | T::Semi | T::Eof | T::Fn | T::Bad) { lx.next() }
        if lx.tok != T::LBrace { return None }
        let open = lx.start;
        let (end, nl) = skip_body(lx.src, lx.end as usize);
        let Some(end) = end else {
            self.diags.push(why_unclosed(lx.src, open));
            // Probably a missing `}`: carry on from the next item that starts a line.
            lx.pos = open as usize + 1;
            return None;
        };
        lx.nl += nl;
        lx.pos = end;
        lx.end = end as u32;
        lx.next();
        let bare = h.params.is_empty() && h.lifetimes.is_empty();
        let unit = |t: &Type| *t == Type::Prim(Prim::Unit);
        let plain = bare && (unit(&h.ret) || matches!(&h.ret, Type::Result(r) if unit(&r.0)));
        let (name, at) = (&self.src[h.name.0 as usize..h.name.1 as usize], h.name);
        let mut bad = |code, m: &str| self.diags.push(diag(code, at.0, at.1, m.into()));
        if owner.is_some() {
            if attrs.test { bad("bad-test", "a test cannot be part of an `impl` block") }
        } else if name == "main" && attrs.test {
            bad("bad-main", "`main` cannot be a test");
        } else if name == "main" && !plain {
            bad("bad-main", "`main` takes no parameters, and returns nothing or a `Result<(), E>`");
        } else if attrs.test && !plain {
            bad("bad-test", "a test takes no parameters, and returns nothing or a `Result<(), E>`");
        }
        Some((at, h.hash, Sig::Fn(h.into_sig())))
    }

    /// The rest of `impl Name { .. }`. False if it could not be read to its end.
    fn impl_block(&mut self) -> bool {
        let src = self.src;
        let lx = &mut self.lx;
        let at = (lx.start, lx.end);
        if lx.tok == T::Lt {
            self.diags.push(diag("unsupported", at.0, at.1, "generic `impl` blocks are not supported".into()));
            return false;
        }
        if lx.tok != T::Ident { self.diags.push(item::unexpected(lx, "the name of a struct or enum")); return false }
        lx.next();
        if lx.tok != T::LBrace {
            let traits = matches!(lx.tok, T::For | T::Lt | T::PathSep);
            self.diags.push(if traits {
                diag("unsupported", at.0, lx.end, "implementing traits is not supported; write `impl Name { .. }`".into())
            } else {
                item::unexpected(lx, "`{`")
            });
            return false;
        }
        let open = lx.start;
        lx.next();
        self.impls.push(at);
        if !self.items(Some(&src[at.0 as usize..at.1 as usize])) { return true }
        if self.lx.tok == T::Eof {
            self.diags.push(why_unclosed(src.as_bytes(), open));
            return true;
        }
        if self.lx.tok == T::RBrace { self.lx.next() }
        true
    }

    fn add(&mut self, owner: Option<&str>, at: (u32, u32), hash: u32, sig: Sig, (start, end): (u32, u32), line: u32, is_test: bool) {
        let short = &self.src[at.0 as usize..at.1 as usize];
        let name = match owner { Some(o) => format!("{o}::{short}"), None => short.to_string() };
        // Only plain functions and constants come with the hash of their full name.
        let hash = if owner.is_some() || hash == 0 { lex::hash(name.as_bytes()) } else { hash };
        if let Some(i) = self.names.insert(&self.items, name.as_bytes(), hash) {
            // Rust keeps the names of types apart from others.
            let is_struct = |s: &Sig| matches!(s, Sig::Struct(_));
            self.diags.push(if is_struct(&self.items[i].sig) != is_struct(&sig) {
                diag("unsupported", at.0, at.1, format!("`{name}` is both a type and something else; use different names"))
            } else {
                diag("duplicate-name", at.0, at.1, format!("`{name}` is defined more than once"))
            });
        }
        // Counting from the item before keeps this fast when all stand on one line.
        let (from, before) = self.items.last().map_or((0, 0), |i| (i.start, i.col));
        let gap = &self.src.as_bytes()[from as usize..start as usize];
        let (gap, before) = match gap.iter().rposition(|&c| c == b'\n') { Some(i) => (&gap[i + 1..], 0), None => (gap, before) };
        let col = before + gap.iter().filter(|&&c| c & 0xC0 != 0x80).count() as u32;
        self.items.push(Item { name, sig, start, end, line, col, is_test });
    }

    /// Every `impl` block must be for a struct or enum of this file.
    fn check_impls(&mut self) {
        for (s, e) in std::mem::take(&mut self.impls) {
            let name = &self.src[s as usize..e as usize];
            let found = self.names.find(&self.items, name.as_bytes(), lex::hash(name.as_bytes())).ok();
            if found.is_some_and(|i| matches!(self.items[i].sig, Sig::Struct(_))) { continue }
            let structs = self.items.iter().filter(|i| matches!(i.sig, Sig::Struct(_))).map(|i| i.name.as_bytes());
            let fix = crate::suggest(name.as_bytes(), structs)
                .map(|n| Fix { description: format!("use `{n}`"), start: s, end: e, replacement: n });
            self.diags.push(crate::diag_fix("unknown-type", s, e, format!("there is no struct or enum `{name}` in this file"), fix));
        }
    }
}

/// The body that starts at `open` runs to the end of the file. Say why.
#[cold]
fn why_unclosed(s: &[u8], open: u32) -> Diag {
    let report = |code, at: usize, len: usize, msg: &str| diag(code, at as u32, (at + len) as u32, msg.into());
    // After a missing quote, text and code swap places, so the first string
    // that spans lines is the likely culprit.
    let mut long_string = None;
    let mut p = open as usize;
    while p < s.len() {
        let special = if matches!(s[p], b'"' | b'\'' | b'/') { skip_special(s, p) } else { None };
        let Some((q, newlines)) = special else { p += 1; continue };
        if s[p] == b'"' {
            if q == s.len() && (q == p + 1 || !matches!(s[q - 1], b'"' | b'#')) {
                return report("unclosed-string", long_string.unwrap_or(p), 1, "this string is never closed");
            }
            if newlines > 0 && long_string.is_none() { long_string = Some(p) }
        } else if s[p..].starts_with(b"/*") && q == s.len() && !s[p + 2..].ends_with(b"*/") {
            return report("unclosed-comment", p, 2, "this comment is never closed");
        }
        p = q;
    }
    report("unclosed-brace", open as usize, 1, "this `{` is never closed")
}

/// Continue at the next line that starts, in column 1, like an item.
fn recover(lx: &mut Lexer) {
    let s = lx.src;
    let mut p = lx.pos;
    while let Some(i) = s[p.min(s.len())..].iter().position(|&c| c == b'\n') {
        p += i + 1;
        lx.nl += 1;
        let line = &s[p..];
        if [&b"fn "[..], b"pub ", b"#[", b"struct ", b"enum ", b"impl ", b"const "].iter().any(|w| line.starts_with(w)) {
            lx.pos = p;
            return lx.next();
        }
    }
    lx.stop();
}

/// Skip an unsupported item: to its `;`, or past its `{ .. }`.
fn recover_item(lx: &mut Lexer) {
    let mut to_semi = matches!(&lx.src[lx.start as usize..lx.end as usize], b"use" | b"const" | b"static" | b"type");
    let known = matches!(lx.tok, T::ItemKw | T::Ident | T::OtherKw);
    if !known { return recover(lx) }
    loop {
        lx.next();
        match lx.tok {
            T::Eof => return,
            T::Bad => return recover(lx),
            T::Fn => to_semi = false,
            T::Semi => return lx.next(),
            T::LBrace => {
                let (end, nl) = skip_body(lx.src, lx.pos);
                let Some(end) = end else { return lx.stop() };
                lx.nl += nl;
                lx.pos = end;
                if !to_semi { return lx.next() }
            }
            _ => {}
        }
    }
}

/// A fix that inserts text.
pub fn insert(at: u32, text: &str, description: &str) -> Fix {
    Fix { description: description.into(), start: at, end: at, replacement: text.into() }
}
