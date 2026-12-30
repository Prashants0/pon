//! A streaming lexer over bytes. It never allocates except to record line starts.
use crate::list::List;
use crate::marks;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
#[repr(u8)]
pub enum T {
    Eof,
    /// Invalid text; `Lexer::bad` says why.
    Bad,
    Ident,
    Underscore,
    Int,
    Float,
    /// Also `r"..."`, which begins with the `r`.
    Str,
    /// Also `b'a'`, which begins with the `b`.
    Char,
    Lifetime,
    OuterDoc,
    InnerDoc,
    // Keywords
    As, Break, Continue, Else, False, Fn, For, If, In, Let, Loop, Match, Mut, Pub, Return, True, While,
    Const, Impl, Struct,
    /// `self` and `Self`.
    SelfValue, SelfType,
    /// Begins an item: enum, and use, trait and others that are not supported.
    ItemKw,
    /// Any other reserved word.
    OtherKw,
    // Punctuation
    LParen, RParen, LBrace, RBrace, LBracket, RBracket,
    Comma, Semi, Colon, PathSep, Dot, DotDot, Arrow, FatArrow, LArrow, Hash, Question, At, OtherPunct,
    Eq, Not, AndAnd, OrOr,
    // Binary operators, in the order of BinOp then CmpOp
    Plus, Minus, Star, Slash, Percent, And, Or, Caret, Shl, Shr,
    EqEq, Ne, Lt, Le, Gt, Ge,
    // Compound assignment, in the order of BinOp
    PlusEq, MinusEq, StarEq, SlashEq, PercentEq, AndEq, OrEq, CaretEq, ShlEq, ShrEq,
    /// `crate` or `super`, with which a path begins. It stands here to keep the numbers of the others small.
    Up,
    // Only in what a macro made, see `marks`.
    /// Where a group begins that no brackets show: a fragment or what a call became.
    Open,
    Close,
    /// Where a macro was defined in a function.
    Defined,
}

#[derive(Clone, Copy, Debug)]
pub struct Bad { pub code: &'static str, pub msg: &'static str }

#[derive(Clone)]
pub struct Lexer<'a> {
    pub src: &'a [u8],
    pub pos: usize,
    // The current token
    pub tok: T,
    pub start: u32,
    pub end: u32,
    /// Set for `Ident` and `SelfValue`.
    pub hash: u32,
    pub prev_end: u32,
    pub bad: Bad,
    /// Newlines passed so far.
    pub nl: u32,
    /// Offset just after each newline, when `track` is set.
    pub lines: List<u32>,
    track: bool,
    /// May a type leave a part open, as in `Vec<_>`?
    pub open: bool,
    /// Was this written by the compiler itself, so that there may be names of blocks in it? See `modules::BLOCK`.
    pub made: bool,
    /// Marks mean something here, because the text is what macros made. In a file as it was written they are errors.
    pub marked: bool,
}

const fn ident_table() -> [bool; 256] {
    let mut t = [false; 256];
    let mut i = 0;
    while i < 256 {
        let c = i as u8;
        t[i] = c.is_ascii_alphanumeric() || c == b'_';
        i += 1;
    }
    t
}
static IDENT: [bool; 256] = ident_table();
pub fn is_ident(c: u8) -> bool { IDENT[c as usize] }

/// What a token may be that begins with a certain byte: one that ends there, or one of the others here, which
/// no token is otherwise. A single jump then decides what was up to six comparisons.
const fn first_table() -> [T; 256] {
    let mut t = [T::Bad; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = match i as u8 {
            b' ' | b'\t' | b'\r' | 0x0B | 0x0C => SPACE,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => T::Ident,
            b'0'..=b'9' => T::Int,
            b'(' => T::LParen, b')' => T::RParen, b'{' => T::LBrace, b'}' => T::RBrace, b'[' => T::LBracket, b']' => T::RBracket,
            b',' => T::Comma, b';' => T::Semi, b'#' => T::Hash, b'?' => T::Question, b'@' => T::At, b'$' | b'~' => T::OtherPunct,
            _ => T::Bad,
        };
        i += 1;
    }
    t
}
static FIRST: [T; 256] = first_table();
/// Stands for the bytes between tokens.
const SPACE: T = T::Eof;

/// Hash used for locals and for the function table.
#[inline]
pub const fn hash(s: &[u8]) -> u32 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = s.len() as u64;
    let mut rest = s;
    while let Some((c, r)) = rest.split_first_chunk::<8>() {
        h = (h.rotate_left(23) ^ u64::from_le_bytes(*c)).wrapping_mul(K);
        rest = r;
    }
    let n = rest.len();
    let tail = if n >= 4 {
        let a = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as u64;
        let b = u32::from_le_bytes([rest[n - 4], rest[n - 3], rest[n - 2], rest[n - 1]]) as u64;
        a | b << 32
    } else if n > 0 {
        rest[0] as u64 | (rest[n / 2] as u64) << 8 | (rest[n - 1] as u64) << 16
    } else {
        0
    };
    h = (h.rotate_left(23) ^ tail).wrapping_mul(K);
    // Tables use the low bits of the result. One multiplication does not carry the last
    // characters down to them, so names such as `f_1` and `f_2` would all collide.
    h = (h ^ h >> 32).wrapping_mul(K);
    (h >> 32) as u32
}

// Single-letter locals recur throughout a function and cannot be keywords.
static LETTER_HASH: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() { table[i] = hash(&[i as u8]); i += 1 }
    table
};

/// Text-direction control characters, which rustc rejects in comments and strings.
pub fn has_bidi(s: &[u8]) -> bool {
    s.windows(3).any(|w| {
        w[0] == 0xE2 && (w[1] == 0x80 && (0xAA..=0xAE).contains(&w[2]) || w[1] == 0x81 && (0xA6..=0xA9).contains(&w[2]))
    })
}

fn keyword(s: &[u8]) -> T {
    // All keywords are 2 to 8 bytes long.
    match s.len() {
        2 => match s {
            b"as" => T::As, b"fn" => T::Fn, b"if" => T::If, b"in" => T::In, b"do" => T::OtherKw, _ => T::Ident,
        },
        3 => match s {
            b"let" => T::Let, b"mut" => T::Mut, b"pub" => T::Pub, b"for" => T::For,
            b"use" | b"mod" => T::ItemKw, b"box" | b"dyn" | b"gen" | b"ref" | b"try" => T::OtherKw, _ => T::Ident,
        },
        4 => match s {
            b"else" => T::Else, b"loop" => T::Loop, b"true" => T::True,
            b"impl" => T::Impl, b"self" => T::SelfValue, b"Self" => T::SelfType,
            b"enum" | b"type" => T::ItemKw,
            b"move" | b"priv" => T::OtherKw, _ => T::Ident,
        },
        5 => match s {
            b"while" => T::While, b"break" => T::Break, b"false" => T::False, b"match" => T::Match,
            b"const" => T::Const, b"trait" => T::ItemKw,
            b"crate" | b"super" => T::Up,
            b"async" | b"await" | b"where" | b"final" | b"macro" | b"yield" => T::OtherKw,
            _ => T::Ident,
        },
        6 => match s {
            b"return" => T::Return, b"struct" => T::Struct, b"static" | b"extern" => T::ItemKw,
            b"unsafe" | b"become" | b"typeof" => T::OtherKw, _ => T::Ident,
        },
        7 => match s { b"unsized" | b"virtual" => T::OtherKw, _ => T::Ident },
        8 => match s {
            b"continue" => T::Continue, b"abstract" | b"override" => T::OtherKw, _ => T::Ident,
        },
        _ => T::Ident,
    }
}

impl<'a> Lexer<'a> {
    /// Call `next` to load the first token.
    pub fn new(src: &'a str, track_lines: bool) -> Self {
        Lexer {
            src: src.as_bytes(), pos: 0, tok: T::Eof, start: 0, end: 0, hash: 0, prev_end: 0,
            bad: Bad { code: "syntax", msg: "" }, nl: 0,
            lines: if track_lines { List::with_room(16) } else { List::default() }, track: track_lines, open: false, made: false, marked: true,
        }
    }

    #[inline(always)]
    fn at(&self, p: usize) -> u8 { self.src.get(p).copied().unwrap_or(0) }

    #[inline(always)]
    fn newline(&mut self, after: usize) {
        self.nl += 1;
        if self.track { self.lines.push(after as u32) }
    }

    /// Jump to the end of the text, so that every later token is `Eof`.
    pub fn stop(&mut self) {
        self.pos = self.src.len();
        self.tok = T::Eof;
        self.start = self.pos as u32;
        self.end = self.start;
    }

    /// Is a `<` next? It may be the first of `<<`, as in `Vec<<T as Trait>::Name>`.
    pub fn at_angle(&mut self) -> bool {
        if self.tok == T::Shl { (self.tok, self.end, self.pos) = (T::Lt, self.start + 1, self.start as usize + 1) }
        self.tok == T::Lt
    }
    /// Take the first `>` off a token such as `>>`, for the end of `Vec<Vec<i32>>`. False if there is none.
    pub fn close_angle(&mut self) -> bool {
        let rest = match self.tok { T::Gt => { self.next(); return true } T::Shr => T::Gt, T::Ge => T::Eq, T::ShrEq => T::Ge, _ => return false };
        (self.tok, self.prev_end) = (rest, self.start + 1);
        self.start += 1;
        true
    }

    #[inline]
    fn put(&mut self, t: T, start: usize, end: usize) {
        self.tok = t;
        self.start = start as u32;
        self.end = end as u32;
        self.pos = end;
    }

    #[cold]
    fn fail(&mut self, start: usize, end: usize, code: &'static str, msg: &'static str) {
        self.bad = Bad { code, msg };
        // Keep ranges on character boundaries.
        let mut end = end.min(self.src.len());
        while end < self.src.len() && self.src[end] & 0xC0 == 0x80 { end += 1 }
        self.put(T::Bad, start, end);
    }

    // Keep the larger scanners out of this loop. Saving all the registers
    // they use would charge even a single punctuation token for their work.
    pub fn next(&mut self) {
        self.prev_end = self.end;
        let mut p = self.pos;
        loop {
            let c = self.at(p);
            match FIRST[c as usize] {
                SPACE => { p += 1; continue }
                T::Ident => return self.ident(p),
                T::Int => return self.number(p),
                T::Bad => {}
                alone => return self.put(alone, p, p + 1),
            }
            match c {
                b'\n' => { p += 1; self.newline(p) }
                b'/' if matches!(self.at(p + 1), b'/' | b'*') => match self.comment(p) {
                    Some(q) => p = q,
                    None => return,
                },
                b'"' => return self.string(p, p),
                b'\'' => return self.quote(p),
                0 if p >= self.src.len() => {
                    let n = self.src.len();
                    return self.put(T::Eof, n, n);
                }
                _ => return self.punct(p, c),
            }
        }
    }

    #[inline(never)]
    fn ident(&mut self, start: usize) {
        let mut p = start + 1;
        while p < self.src.len() && is_ident(self.src[p]) { p += 1 }
        let s = &self.src[start..p];
        match self.at(p) {
            b'"' | b'#' if matches!(s, b"r" | b"br") && raw_hashes(self.src, p).is_some() => return self.raw_string(start, p),
            b'"' if s == b"b" => return self.string(start, p),
            b'\'' if s == b"b" && char_literal_end(self.src, p).is_some() => {
                let end = char_literal_end(self.src, p).unwrap_or(p);
                return self.character(start, end);
            }
            b'"' | b'#' | b'\'' => return self.fail(start, p + 1, "unsupported", match s {
                b"r" => "raw identifiers are not supported; choose a name that is not a keyword, such as `type_`",
                b"cr" | b"c" => "C strings are not supported; use a byte string like `b\"..\\0\"` or a normal `&str` instead",
                _ => "Rust reserves this prefix; put a space after the name",
            }),
            0x80.. => return self.non_ascii(start, p),
            _ => {}
        }
        if let [c] = s {
            if *c == b'_' { return self.put(T::Underscore, start, p) }
            self.hash = LETTER_HASH[*c as usize];
            return self.put(T::Ident, start, p);
        }
        let t = keyword(s);
        if t == T::Ident || t == T::SelfValue { self.hash = hash(s) }
        self.put(t, start, p);
    }

    #[cold]
    fn non_ascii(&mut self, start: usize, mut p: usize) {
        // The name of a crate as macros write it, which nobody else can.
        let is_crate = self.marked && start < p && self.src[p..].starts_with("\u{b9}".as_bytes()) && !self.src[p + 2..].iter().take_while(|c| **c >= 0x80 || is_ident(**c)).any(|c| *c >= 0x80);
        while p < self.src.len() && (self.src[p] >= 0x80 || is_ident(self.src[p])) { p += 1 }
        if self.made || is_crate {
            self.hash = hash(&self.src[start..p]);
            return self.put(T::Ident, start, p);
        }
        self.fail(start, p, "unsupported", "non-ASCII characters are only supported in strings and comments; use ASCII letters and digits for names");
    }

    #[inline(never)]
    fn number(&mut self, start: usize) {
        let mut p = start + 1;
        let radix = self.src[start] == b'0' && matches!(self.at(p), b'x' | b'o' | b'b');
        if !radix {
            while matches!(self.at(p), b'0'..=b'9' | b'_') { p += 1 }
            // A decimal with no suffix ends here. Only a dot, an identifier
            // byte or a non-ASCII continuation needs more scanning.
            let next = self.at(p);
            if next < 0x80 && next != b'.' && !is_ident(next) { return self.put(T::Int, start, p) }
            let exp = matches!(next, b'e' | b'E');
            let after = self.at(p + 1);
            let dot = self.at(p) == b'.' && after != b'.' && after < 0x80 && !(is_ident(after) && !after.is_ascii_digit());
            if exp || dot {
                p += 1;
                if exp && matches!(self.at(p), b'+' | b'-') { p += 1 }
                while is_ident(self.at(p)) { p += 1 }
                if dot && matches!(self.at(p), b'+' | b'-') && matches!(self.at(p - 1), b'e' | b'E') {
                    p += 1;
                    while is_ident(self.at(p)) { p += 1 }
                }
                return self.put(T::Float, start, p);
            }
        }
        while is_ident(self.at(p)) { p += 1 }
        match self.at(p) {
            0x80.. => return self.non_ascii(start, p),
            _ => {}
        }
        let s = &self.src[start..p];
        let float = !radix && (s.ends_with(b"f32") || s.ends_with(b"f64"));
        self.put(if float { T::Float } else { T::Int }, start, p);
    }

    /// Skip a comment, or make a token of a doc comment and return None.
    #[inline(never)]
    fn comment(&mut self, start: usize) -> Option<usize> {
        let mut p = start + 2;
        let line = self.src[start + 1] == b'/';
        let (c2, c3) = (self.at(p), self.at(p + 1));
        let mut any = 0;
        if line {
            while p < self.src.len() && self.src[p] != b'\n' { any |= self.src[p]; p += 1 }
        } else {
            let mut depth = 1;
            loop {
                if p >= self.src.len() {
                    self.fail(start, start + 2, "unclosed-comment", "this comment is never closed");
                    return None;
                }
                let c = self.src[p];
                any |= c;
                p += 1;
                if c == b'\n' {
                    self.newline(p);
                } else if c == b'/' && self.at(p) == b'*' {
                    depth += 1;
                    p += 1;
                } else if c == b'*' && self.at(p) == b'/' {
                    depth -= 1;
                    p += 1;
                    if depth == 0 { break }
                }
            }
        }
        if any >= 0x80 && has_bidi(&self.src[start..p]) {
            self.fail(start, p, "bidi-character", "comment contains a character that changes text direction");
            return None;
        }
        let outer = if line { c2 == b'/' && c3 != b'/' } else { c2 == b'*' && c3 != b'*' && c3 != b'/' };
        if !outer && c2 != b'!' { return Some(p) }
        let body = &self.src[start..p];
        let bare_cr = body.iter().enumerate().any(|(i, &c)| c == b'\r' && self.at(start + i + 1) != b'\n');
        if bare_cr {
            self.fail(start, p, "syntax", "carriage return in a doc comment");
        } else {
            self.put(if outer { T::OuterDoc } else { T::InnerDoc }, start, p);
        }
        None
    }

    /// `"..."` or `b"..."`, the quote being at `p`.
    fn string(&mut self, start: usize, p: usize) {
        let mut p = p + 1;
        loop {
            if p >= self.src.len() {
                return self.fail(start, start + 1, "unclosed-string", "this string is never closed");
            }
            let c = self.src[p];
            p += 1;
            match c {
                b'"' => break,
                b'\n' => self.newline(p),
                b'\\' if p < self.src.len() => {
                    if self.src[p] == b'\n' { self.newline(p + 1) }
                    p += 1;
                }
                _ => {}
            }
        }
        if self.at(p) >= 0x80 || is_ident(self.at(p)) {
            return self.fail(start, p, "syntax", "a string cannot have a suffix");
        }
        self.put(T::Str, start, p);
    }

    /// `r"..."` or `r#"..."#`, or the same after a `b`, the quote or first `#` being at `p`.
    fn raw_string(&mut self, start: usize, p: usize) {
        let hashes = raw_hashes(self.src, p).unwrap_or(0);
        let mut p = p + hashes + 1;
        loop {
            match self.src.get(p) {
                None => return self.fail(start, start + 1, "unclosed-string", "this string is never closed"),
                Some(b'\n') => self.newline(p + 1),
                Some(b'"') if self.src[p + 1..].iter().take(hashes).filter(|c| **c == b'#').count() == hashes => break,
                _ => {}
            }
            p += 1;
        }
        p += 1 + hashes;
        if self.at(p) >= 0x80 || is_ident(self.at(p)) {
            return self.fail(start, p, "syntax", "a string cannot have a suffix");
        }
        self.put(T::Str, start, p);
    }

    fn character(&mut self, start: usize, end: usize) {
        if self.at(end) >= 0x80 || is_ident(self.at(end)) {
            return self.fail(start, end, "syntax", "a character cannot have a suffix");
        }
        self.put(T::Char, start, end);
    }

    fn quote(&mut self, start: usize) {
        let end = char_literal_end(self.src, start);
        if let Some(e) = end { return self.character(start, e) }
        let mut p = start + 1;
        while is_ident(self.at(p)) { p += 1 }
        if p == start + 1 {
            self.fail(start, p, "syntax", "unexpected `'`");
        } else if self.at(p) == b'\'' {
            self.fail(start, p + 1, "bad-character", "`'` is for a single character; write text in `\"`");
        } else {
            self.put(T::Lifetime, start, p);
        }
    }

    fn punct(&mut self, p: usize, c: u8) {
        let (c1, c2) = (self.at(p + 1), self.at(p + 2));
        // (token, length), choosing the longest match as rustc does.
        let op_eq = |a: T, b: T| if c1 == b'=' { (b, 2) } else { (a, 1) };
        let (t, n) = match c {
            b'=' => match c1 { b'=' => (T::EqEq, 2), b'>' => (T::FatArrow, 2), _ => (T::Eq, 1) },
            b'+' => op_eq(T::Plus, T::PlusEq),
            b'-' => if c1 == b'>' { (T::Arrow, 2) } else { op_eq(T::Minus, T::MinusEq) },
            b'*' => op_eq(T::Star, T::StarEq),
            b'/' => op_eq(T::Slash, T::SlashEq),
            b'%' => op_eq(T::Percent, T::PercentEq),
            b'^' => op_eq(T::Caret, T::CaretEq),
            b'!' => op_eq(T::Not, T::Ne),
            b'&' => if c1 == b'&' { (T::AndAnd, 2) } else { op_eq(T::And, T::AndEq) },
            b'|' => if c1 == b'|' { (T::OrOr, 2) } else { op_eq(T::Or, T::OrEq) },
            b'<' => match (c1, c2) {
                (b'<', b'=') => (T::ShlEq, 3),
                (b'<', _) => (T::Shl, 2),
                (b'=', _) => (T::Le, 2),
                (b'-', _) => (T::LArrow, 2),
                _ => (T::Lt, 1),
            },
            b'>' => match (c1, c2) {
                (b'>', b'=') => (T::ShrEq, 3),
                (b'>', _) => (T::Shr, 2),
                (b'=', _) => (T::Ge, 2),
                _ => (T::Gt, 1),
            },
            b':' => if c1 == b':' { (T::PathSep, 2) } else { (T::Colon, 1) },
            b'.' => match (c1, c2) {
                (b'.', b'.' | b'=') => (T::DotDot, 3),
                (b'.', _) => (T::DotDot, 2),
                _ => (T::Dot, 1),
            },
            0x80.. => return self.non_ascii(p, p),
            _ => return self.other(p),
        };
        self.put(t, p, p + n);
    }

    /// The mark at `p`, or what follows it if that is about the next token. Nothing else can stand there.
    #[cold]
    #[inline(never)]
    fn other(&mut self, p: usize) {
        if !self.marked || !(marks::CONTEXT..=marks::FILE).contains(&self.src[p]) { return self.fail(p, p + 1, "syntax", "unexpected character") }
        let digits = |from: usize| from + self.src[from..].iter().take_while(|c| marks::is_digit(**c)).count();
        match self.src[p] {
            marks::OPEN => self.put(T::Open, p, digits(p + 1)),
            marks::CLOSE => self.put(T::Close, p, p + 1),
            marks::DEFINED => {
                let n = self.src[p..].iter().take_while(|c| marks::is_mark(**c)).count();
                self.put(T::Defined, p, p + n);
            }
            // `end` is still that of the token before.
            _ => { self.pos = digits(p + 1); self.next() }
        }
    }
    /// The text after the current token, from its next token on. What closes a group looks like a bracket that closes.
    #[inline]
    pub fn ahead(&self) -> &'a [u8] {
        let rest = self.src[self.pos..].trim_ascii_start();
        if rest.first().is_some_and(|c| *c < b' ') { marks::skip(rest) } else { rest }
    }
}

/// How many `#` stand at `p`, if a `"` follows them.
pub fn raw_hashes(s: &[u8], p: usize) -> Option<usize> {
    let n = s[p..].iter().take_while(|c| **c == b'#').count();
    (s.get(p + n) == Some(&b'"')).then_some(n)
}

/// If a character literal starts at `start` (a `'`), the offset after it.
pub fn char_literal_end(s: &[u8], start: usize) -> Option<usize> {
    let c = *s.get(start + 1)?;
    if c == b'\\' {
        let mut p = start + 3;
        while *s.get(p)? != b'\'' {
            if s[p] == b'\n' { return None }
            p += 1;
        }
        return Some(p + 1);
    }
    let len = match c { 0..0x80 => 1, 0xE0..0xF0 => 3, 0xF0.. => 4, _ => 2 };
    (c != b'\'' && *s.get(start + 1 + len)? == b'\'').then_some(start + 2 + len)
}

/// Parse an integer token into its value and suffix.
pub fn parse_int(s: &[u8]) -> Result<(u128, &[u8]), (&'static str, &'static str)> {
    let (radix, mut i) = match s {
        [b'0', b'x', ..] => (16u32, 2),
        [b'0', b'o', ..] => (8, 2),
        [b'0', b'b', ..] => (2, 2),
        _ => (10, 0),
    };
    let (mut v, mut any, mut big) = (0u128, false, false);
    while i < s.len() {
        let c = s[i];
        if c != b'_' {
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u32,
                b'a'..=b'f' if radix == 16 => (c - b'a') as u32 + 10,
                b'A'..=b'F' if radix == 16 => (c - b'A') as u32 + 10,
                _ => break,
            };
            if d >= radix { return Err(("bad-literal", "digit is too large for this base")) }
            any = true;
            match v.checked_mul(radix as u128).and_then(|v| v.checked_add(d as u128)) {
                Some(n) => v = n,
                None => big = true,
            }
        }
        i += 1;
    }
    if !any { return Err(("bad-literal", "this number has no digits")) }
    if big { return Err(("literal-out-of-range", "this number is larger than any supported type can hold")) }
    Ok((v, &s[i..]))
}

/// Why rustc cannot read this number wherever it stands. `after`: what comes next.
pub fn bad_number(s: &[u8], after: &[u8]) -> Option<&'static str> {
    let digits = |from: usize| s[from..].iter().take_while(|c| c.is_ascii_digit() || **c == b'_').count() + from;
    let empty = |at: usize| {
        let at = at + 1 + matches!(s.get(at + 1), Some(b'+' | b'-')) as usize;
        !s[at..digits(at)].iter().any(u8::is_ascii_digit)
    };
    if let [b'0', b'x' | b'o' | b'b', ..] = s {
        if let Err(("bad-literal", m)) = parse_int(s) { return Some(m) }
        // Also after more digits than fit in any type.
        let digit = |c: &&u8| **c == b'_' || if s[1] == b'x' { c.is_ascii_hexdigit() } else { c.is_ascii_digit() };
        let rest = &s[2 + s[2..].iter().take_while(digit).count()..];
        // In the others `e` is a digit, or cannot come there.
        if matches!(rest, [b'e' | b'E', ..]) { return Some(if empty(s.len() - rest.len()) { "the exponent of this number has no digits" } else { NO_POINT }) }
        let named = |c: u8| c == b'_' || c.is_ascii_alphabetic() || c >= 0x80;
        return (rest.is_empty() && after.first() == Some(&b'.') && !after.get(1).is_some_and(|&c| c == b'.' || named(c))).then_some(NO_POINT);
    }
    let mut at = digits(0);
    if s.get(at) == Some(&b'.') { at = digits(at + 1) }
    (matches!(s.get(at), Some(b'e' | b'E')) && empty(at)).then_some("the exponent of this number has no digits")
}
const NO_POINT: &str = "a number with a point or an exponent must be written in decimal";

/// Parse a decimal token such as `1_000.5f64`, `1.5f32`, `2.` or `1e-3`.
/// Returns `(bits, suffix)` where `suffix` is `Some(Prim::F32 | Prim::F64)` or `None`.
pub fn parse_float(s: &[u8]) -> Result<(u64, Option<crate::Prim>), (&'static str, String)> {
    let (text, suffix) = split_float(s)?;
    match &*suffix {
        "" => match text.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok((v.to_bits(), None)),
            Ok(_) => Err(("literal-out-of-range", "this number does not fit in `f64`".into())),
            Err(_) => Err(("bad-literal", "malformed number".into())),
        },
        "f64" => match text.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok((v.to_bits(), Some(crate::Prim::F64))),
            Ok(_) => Err(("literal-out-of-range", "this number does not fit in `f64`".into())),
            Err(_) => Err(("bad-literal", "malformed number".into())),
        },
        "f32" => match text.parse::<f32>() {
            Ok(v) if v.is_finite() => Ok((v.to_bits() as u64, Some(crate::Prim::F32))),
            Ok(_) => Err(("literal-out-of-range", "this number does not fit in `f32`".into())),
            Err(_) => Err(("bad-literal", "malformed number".into())),
        },
        "f16" | "f128" => Err(("unsupported", format!("type `{suffix}` is not supported; use f32 or f64"))),
        _ => Err(("bad-literal", format!("`{suffix}` cannot follow a decimal number"))),
    }
}

/// The same where a number may be too large, which makes it endless.
#[cold]
pub fn cut_float(s: &[u8]) -> Result<(u64, Option<crate::Prim>), (&'static str, String)> {
    let r = parse_float(s);
    if !matches!(r, Err(("literal-out-of-range", _))) { return r }
    let (_, suffix) = split_float(s)?;
    Ok(match &*suffix { "f32" => (f32::INFINITY.to_bits() as u64, Some(crate::Prim::F32)), s => (f64::INFINITY.to_bits(), (s == "f64").then_some(crate::Prim::F64)) })
}

/// Parse an unsuffixed decimal token directly as `f32` (no double rounding).
pub fn parse_f32(s: &[u8]) -> Result<u32, (&'static str, String)> {
    let (text, _) = split_float(s)?;
    match text.parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(v.to_bits()),
        Ok(_) => Err(("literal-out-of-range", "this number does not fit in `f32`".into())),
        Err(_) => Err(("bad-literal", "malformed number".into())),
    }
}

fn split_float(s: &[u8]) -> Result<(String, String), (&'static str, String)> {
    let bad = |m: &str| Err(("bad-literal", m.to_string()));
    let mut text = String::with_capacity(s.len());
    let mut i = 0;
    let digits = |i: &mut usize, text: &mut String| {
        let from = text.len();
        while let Some(c @ (b'0'..=b'9' | b'_')) = s.get(*i) {
            if *c != b'_' { text.push(*c as char) }
            *i += 1;
        }
        text.len() > from
    };
    digits(&mut i, &mut text);
    if s.get(i) == Some(&b'.') {
        text.push('.');
        i += 1;
        digits(&mut i, &mut text);
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        text.push('e');
        i += 1;
        if let Some(c @ (b'+' | b'-')) = s.get(i) { text.push(*c as char); i += 1 }
        if s.get(i) == Some(&b'_') { return bad("write the exponent without a leading `_`") }
        if !digits(&mut i, &mut text) { return bad("the exponent of this number has no digits") }
    }
    Ok((text, String::from_utf8_lossy(&s[i..]).into_owned()))
}
