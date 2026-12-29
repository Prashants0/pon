//! The parts of items that are not code: attributes, signatures, fields and
//! variants, constants and written types. `scan` and `lower_fn` share them.
use crate::lex::{self, Lexer, T};
use crate::types::{BOOL, FAULTS, ISIZE, Tv, is_int_ty, limit};
use crate::{ConstSig, ConstValue, FieldSig, FnSig, Form, Len, Prim, StructSig, Type, VariantSig, diag, diag_fix};
use pon_ir::{Diag, Fix};

/// Deepest nesting of a written type.
const MAX_TYPE_NEST: u32 = 24;

const PRIMS: [(&str, Prim); 14] = [
    ("()", Prim::Unit), ("bool", Prim::Bool), ("i32", Prim::I32), ("u32", Prim::U32), ("i64", Prim::I64), ("u64", Prim::U64),
    ("usize", Prim::Usize), ("i8", Prim::I8), ("u8", Prim::U8), ("i16", Prim::I16), ("u16", Prim::U16), ("f64", Prim::F64),
    ("isize", Prim::Isize), ("char", Prim::Char),
];
/// Name of a primitive type given its number.
pub fn prim_name(t: Tv) -> &'static str { PRIMS[t as usize].0 }

pub fn prim(s: &[u8]) -> Option<Prim> {
    Some(match s {
        b"i32" => Prim::I32, b"u32" => Prim::U32, b"i64" => Prim::I64, b"u64" => Prim::U64, b"usize" => Prim::Usize,
        b"bool" => Prim::Bool, b"f64" => Prim::F64, b"u8" => Prim::U8, b"i8" => Prim::I8, b"i16" => Prim::I16, b"u16" => Prim::U16,
        b"isize" => Prim::Isize, b"char" => Prim::Char, _ => return None,
    })
}

/// Types of Rust that Pon knows of but does not have.
pub const OTHER_TYPES: [&str; 8] = ["i128", "u128", "f32", "f16", "f128", "Box", "HashMap", "HashSet"];

pub struct Param {
    pub name: (u32, u32),
    pub hash: u32,
    pub ty: Type,
    pub ty_at: (u32, u32),
    pub mutable: bool,
    pub wild: bool,
    /// It is a pattern, which stands at `name`.
    pub apart: bool,
}
#[derive(Default)]
pub struct Header {
    pub name: (u32, u32), pub hash: u32, pub params: Vec<Param>, pub ret: Type, pub ret_at: (u32, u32), pub has_self: bool,
    /// The lifetimes declared in `<..>`.
    pub lifetimes: Vec<Life>,
    /// Parameters from which the result borrows, as bits.
    pub from: u8,
    /// The same for each lifetime in the result, in the order they are written. Empty if that
    /// is the same for all.
    pub each: Vec<u8>,
    /// For each parameter, those whose references have the same lifetime.
    pub same: [u8; 8],
    /// Parameters with references of several lifetimes in them, as bits.
    pub mixed: u8,
}

/// The lifetime of a reference in a signature, and where it stands.
#[derive(Clone, Copy)]
pub struct Life { pub hash: u32, pub at: (u32, u32) }
/// It is not written.
const ELIDED: u32 = 0;
fn life(lx: &Lexer) -> Life { Life { hash: if text(lx) == b"'_" { ELIDED } else { lex::hash(text(lx)) }, at: (lx.start, lx.end) } }
fn is_static(l: Life) -> bool { l.hash == lex::hash(b"'static") }

/// What the attributes before an item say.
#[derive(Default, Clone, Copy)]
pub struct Attrs { pub test: bool, pub inline: bool, pub derive: Option<(u32, u32)>, pub traits: u8 }
pub const CLONE: u8 = 1;
pub const COPY: u8 = 2;
pub const DEBUG: u8 = 4;
pub const EQ: u8 = 8;
pub const TOTAL: u8 = 16;

pub fn text<'a>(lx: &Lexer<'a>) -> &'a [u8] { &lx.src[lx.start as usize..lx.end as usize] }
fn shown(s: &[u8]) -> std::borrow::Cow<'_, str> { String::from_utf8_lossy(s) }

#[cold]
pub fn unexpected(lx: &Lexer, wanted: &str) -> Diag {
    let (s, e) = (lx.start, lx.end);
    match lx.tok {
        T::Bad => diag(lx.bad.code, s, e, lx.bad.msg.into()),
        T::Eof => diag("syntax", s, e, format!("expected {wanted}, found the end of the text")),
        T::OuterDoc | T::InnerDoc => {
            let d = "a doc comment is not allowed here; use a plain comment".into();
            let fix = lx.src[s as usize..].starts_with(b"//").then(|| Fix {
                description: "use a plain comment".into(), start: s, end: s + 3, replacement: "//".into(),
            });
            diag_fix("doc-comment", s, e, d, fix)
        }
        T::Hash => diag("unsupported", s, e, "attributes are only supported on functions, structs and enums".into()),
        t => {
            let reserved = t >= T::As && t <= T::OtherKw && wanted.ends_with("name");
            let word = if reserved { "the reserved word " } else { "" };
            diag("syntax", s, e, format!("expected {wanted}, found {word}`{}`", shown(text(lx))))
        }
    }
}

/// `#[..]` with `#` as the current token. False after an error.
pub fn attribute(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs) -> bool {
    let start = lx.start;
    lx.next();
    if lx.tok != T::LBracket {
        diags.push(if lx.tok == T::Not {
            diag("unsupported", start, lx.end, "inner attributes `#![..]` are not supported".into())
        } else {
            unexpected(lx, "`[`")
        });
        if lx.tok == T::Not { lx.next() }
        if lx.tok != T::LBracket { return false }
        skip_group(lx);
        return false;
    }
    lx.next();
    let name = text(lx);
    let mut ok = false;
    let mut msg = "only `#[test]`, `#[inline]`, `#[inline(never)]`, `#[inline(always)]`, `#[allow(..)]` and `#[derive(..)]` are supported";
    if matches!(name, b"test" | b"inline") {
        lx.next();
        ok = true;
        if name == b"inline" && lx.tok == T::LParen {
            lx.next();
            ok = matches!(text(lx), b"never" | b"always");
            lx.next();
            if lx.tok == T::Comma { lx.next() }
            ok &= lx.tok == T::RParen;
            lx.next();
        }
        if name == b"test" { attrs.test = true } else { attrs.inline = true }
    } else if name == b"allow" {
        // It is about warnings, of which there are none.
        lx.next();
        ok = lx.tok == T::LParen;
        while ok && lx.tok != T::RParen {
            lx.next();
            ok = matches!(lx.tok, T::Ident | T::PathSep | T::Comma | T::RParen);
        }
        lx.next();
    } else if name == b"derive" {
        lx.next();
        ok = lx.tok == T::LParen;
        if ok { lx.next() }
        while ok && lx.tok != T::RParen {
            let bit = match text(lx) { b"Clone" => CLONE, b"Copy" => COPY, b"Debug" => DEBUG, b"PartialEq" => EQ, b"Eq" => TOTAL, _ => 0 };
            if bit == 0 {
                ok = false;
                msg = "only `Clone`, `Copy`, `Debug`, `PartialEq` and `Eq` can be derived";
            } else if attrs.traits & bit != 0 {
                diags.push(diag("duplicate-name", lx.start, lx.end, format!("`{}` is derived twice", shown(text(lx)))));
            }
            attrs.traits |= bit;
            if ok { lx.next() }
            if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { ok = false }
        }
        if ok { lx.next() }
    }
    if ok && lx.tok == T::RBracket {
        lx.next();
        if name == b"derive" { attrs.derive = Some((start, lx.prev_end)) }
        return true;
    }
    // Skip to the closing bracket.
    let mut depth = 1;
    let mut end = lx.end;
    while !matches!(lx.tok, T::Eof | T::Bad) {
        end = lx.end;
        match lx.tok { T::LBracket => depth += 1, T::RBracket => depth -= 1, _ => {} }
        lx.next();
        if depth == 0 { break }
    }
    diags.push(diag("unsupported", start, end, msg.into()));
    false
}

/// Skip a balanced `(..)`, `[..]` or `{..}` whose opening token is current.
pub fn skip_group(lx: &mut Lexer) {
    let mut depth = 0u32;
    while !matches!(lx.tok, T::Eof | T::Bad) {
        match lx.tok {
            T::LParen | T::LBracket | T::LBrace => depth += 1,
            T::RParen | T::RBracket | T::RBrace => depth = depth.saturating_sub(1),
            _ => {}
        }
        lx.next();
        if depth == 0 { break }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start { Fn, Struct, Enum, Const, Impl }

/// `[pub]` and the keyword of an item, leaving the lexer after it and `line`
/// set to its 1-based line. On failure, reports it and leaves the offending
/// token current. `inside`: in an `impl` block.
pub fn item_start(lx: &mut Lexer, diags: &mut Vec<Diag>, line: &mut u32, inside: bool) -> Option<Start> {
    if lx.tok == T::Pub {
        let at = (lx.start, lx.end);
        lx.next();
        restricted(lx, diags);
        if lx.tok == T::Impl { diags.push(diag("syntax", at.0, at.1, "`impl` cannot be `pub`".into())) }
    }
    let found = match lx.tok {
        T::Fn => Some(Start::Fn),
        T::Const => Some(Start::Const),
        T::Struct if !inside => Some(Start::Struct),
        T::ItemKw if !inside && text(lx) == b"enum" => Some(Start::Enum),
        T::Impl if !inside => Some(Start::Impl),
        _ => None,
    };
    if found.is_some() {
        *line = lx.nl + 1;
        lx.next();
        if found == Some(Start::Const) && lx.tok == T::Fn {
            diags.push(diag("unsupported", lx.prev_end - 5, lx.end, "`const fn` is not supported; write a plain `fn`".into()));
            return None;
        }
        return found;
    }
    let word = shown(text(lx)).into_owned();
    let (s, e) = (lx.start, lx.end);
    let wanted = if inside { "a function or constant" } else { "a function, struct, enum, impl or constant" };
    diags.push(match lx.tok {
        T::ItemKw | T::OtherKw | T::Struct | T::Impl if inside => diag("unsupported", s, e, format!("`{word}` is not supported inside `impl`")),
        T::ItemKw | T::OtherKw => diag("unsupported", s, e, format!("`{word}` items are not supported; only functions, structs, enums, impl blocks and constants are")),
        T::Ident if word == "macro_rules" => diag("unsupported", s, e, "macro definitions are not supported".into()),
        T::RBrace => diag("unexpected-close-brace", s, e, "this `}` closes nothing".into()),
        T::Bad | T::Eof | T::OuterDoc | T::InnerDoc => unexpected(lx, wanted),
        _ => diag("expected-item", s, e, format!("expected {wanted}, found `{word}`")),
    });
    None
}

/// After `pub`: reports and skips `(crate)` and the like.
fn restricted(lx: &mut Lexer, diags: &mut Vec<Diag>) {
    if lx.tok != T::LParen { return }
    diags.push(diag("unsupported", lx.start, lx.end, "restricted visibility such as `pub(crate)` is not supported".into()));
    skip_group(lx);
}

/// Everything from the function's name up to, but not including, `{`. `owner`
/// is the type of the `impl` block around it. Stops at the first syntax error;
/// types that cannot be read are reported and passed over.
pub fn header(lx: &mut Lexer, diags: &mut Vec<Diag>, h: &mut Header, owner: Option<&str>) {
    let before = diags.len();
    if lx.tok != T::Ident { return diags.push(unexpected(lx, "a function name")) }
    h.name = (lx.start, lx.end);
    h.hash = lx.hash;
    lx.next();
    if lx.tok == T::Lt && !generics(lx, diags, h) { return }
    if lx.tok != T::LParen { return diags.push(unexpected(lx, "`(`")) }
    lx.next();
    let mut lives: Vec<Vec<Life>> = vec![];
    while lx.tok != T::RParen {
        let mut p = Param { name: (0, 0), hash: 0, ty: Type::default(), ty_at: (0, 0), mutable: false, wild: false, apart: false };
        let start = lx.start;
        // `&self` and `&mut self`
        let by_ref = lx.tok == T::And;
        let mut own = vec![];
        if by_ref {
            own.push(Life { hash: ELIDED, at: (lx.start, lx.end) });
            lx.next();
            if lx.tok == T::Lifetime { own[0] = life(lx); lx.next() }
        }
        if lx.tok == T::Mut { p.mutable = true; lx.next() }
        p.name = (lx.start, lx.end);
        p.hash = lx.hash;
        if lx.tok == T::SelfValue {
            let Some(owner) = owner else {
                return diags.push(diag("syntax", lx.start, lx.end, "`self` is only allowed in functions inside `impl`".into()));
            };
            if !h.params.is_empty() { return diags.push(diag("syntax", lx.start, lx.end, "`self` must be the first parameter".into())) }
            let this = Box::new(Type::Named(owner.into()));
            p.ty = if !by_ref { *this } else if p.mutable { Type::RefMut(this) } else { Type::Ref(this) };
            p.mutable &= !by_ref;
            p.ty_at = (start, lx.end);
            h.has_self = true;
            lx.next();
            if lx.tok == T::Colon {
                return diags.push(diag("unsupported", lx.start, lx.end, "a type for `self` is not supported; write `self`, `&self` or `&mut self`".into()));
            }
        } else {
            own.clear();
            let next = lx.src[lx.pos..].trim_ascii_start();
            let word = matches!(lx.tok, T::Ident | T::Underscore) && next.starts_with(b":") && !next.starts_with(b"::");
            if by_ref || !word && (matches!(lx.tok, T::LParen | T::LBracket | T::Ident | T::SelfType) || lx.tok == T::OtherKw && text(lx) == b"ref") {
                // The function takes it apart at its start.
                p.apart = true;
                let mut depth = 0;
                while !matches!(lx.tok, T::Eof | T::Bad | T::Semi) && !(depth == 0 && matches!(lx.tok, T::Colon | T::RParen)) {
                    match lx.tok { T::LParen | T::LBracket | T::LBrace => depth += 1, T::RParen | T::RBracket | T::RBrace => depth -= 1, _ => {} }
                    lx.next();
                }
                (p.name, p.hash, p.mutable) = ((start, lx.prev_end), 0, false);
            } else {
                match lx.tok {
                    T::Ident => {}
                    T::Underscore if !p.mutable => p.wild = true,
                    _ => return diags.push(unexpected(lx, "a parameter name")),
                }
                if !p.wild { check_binding(lx, diags) }
                lx.next();
            }
            if lx.tok != T::Colon { return diags.push(unexpected(lx, "`:` and a type")) }
            lx.next();
            let start = lx.start;
            if let Some(t) = ty(lx, diags, true, owner, 0, Some(&mut own)) { p.ty = t }
            p.ty_at = (start, lx.prev_end);
        }
        if h.params.len() >= 8 {
            diags.push(diag("unsupported", p.name.0, p.name.1, "functions with more than 8 parameters are not supported".into()));
        }
        let name = |p: &Param| &lx.src[p.name.0 as usize..p.name.1 as usize];
        if !p.wild && !p.apart && h.params.iter().any(|q| !q.wild && !q.apart && q.hash == p.hash && name(q) == name(&p)) {
            diags.push(diag("duplicate-name", p.name.0, p.name.1, format!("parameter `{}` is declared twice", shown(name(&p)))));
        }
        if h.params.len() < 8 { h.params.push(p); lives.push(own) }
        if lx.tok == T::Comma {
            lx.next();
        } else if lx.tok != T::RParen {
            if diags.len() == before { diags.push(unexpected(lx, "`,` or `)`")) }
            return;
        }
    }
    lx.next();
    let mut result = vec![];
    if lx.tok == T::Arrow {
        lx.next();
        let start = lx.start;
        if let Some(t) = ty(lx, diags, true, owner, 0, Some(&mut result)) { h.ret = t }
        h.ret_at = (start, lx.prev_end);
    }
    lifetimes(lx, diags, h, &lives, &result);
    if lx.tok == T::OtherKw && text(lx) == b"where" {
        diags.push(diag("unsupported", lx.start, lx.end, "`where` clauses are not supported".into()));
    } else if lx.tok != T::LBrace && diags.len() == before {
        diags.push(unexpected(lx, "`{`"));
    }
}

impl Header {
    pub fn into_sig(self) -> FnSig {
        FnSig { params: self.params.into_iter().map(|p| p.ty).collect(), ret: self.ret, has_self: self.has_self, from: self.from, each: self.each }
    }
}

/// `<'a, 'b>` after the name of a function. False after an error.
fn generics(lx: &mut Lexer, diags: &mut Vec<Diag>, h: &mut Header) -> bool {
    lx.next();
    while lx.tok == T::Lifetime {
        let l = life(lx);
        if l.hash == ELIDED || is_static(l) {
            diags.push(diag("reserved-name", l.at.0, l.at.1, format!("`{}` cannot be declared; choose another name", shown(text(lx)))));
        } else if h.lifetimes.iter().any(|o| o.hash == l.hash) {
            diags.push(diag("duplicate-name", l.at.0, l.at.1, format!("lifetime `{}` is declared twice", shown(text(lx)))));
        }
        h.lifetimes.push(l);
        lx.next();
        if lx.tok == T::Colon {
            diags.push(diag("unsupported", l.at.0, lx.end, "bounds on lifetimes are not supported; give both references the same lifetime".into()));
            return false;
        }
        if lx.tok == T::Comma { lx.next() } else { break }
    }
    if lx.close_angle() { return true }
    let known = lx.tok == T::Ident || lx.tok == T::Const;
    diags.push(if known { diag("unsupported", lx.start, lx.end, "generic functions are not supported, except for lifetimes".into()) } else { unexpected(lx, "`>`") });
    false
}

/// Work out what the result borrows from, given the lifetimes in each parameter and in the
/// result. Where none is written, Rust takes that of `self` if it is a reference, and
/// otherwise the only one there is.
fn lifetimes(lx: &Lexer, diags: &mut Vec<Diag>, h: &mut Header, params: &[Vec<Life>], result: &[Life]) {
    if params.iter().all(Vec::is_empty) && result.is_empty() { return }
    for l in params.iter().flatten().chain(result) {
        if l.hash == ELIDED || is_static(*l) || h.lifetimes.iter().any(|o| o.hash == l.hash) { continue }
        let name = shown(&lx.src[l.at.0 as usize..l.at.1 as usize]);
        let fix = h.lifetimes.is_empty().then(|| Fix { description: "declare it".into(), start: h.name.1, end: h.name.1, replacement: format!("<{name}>") });
        diags.push(diag_fix("unknown-lifetime", l.at.0, l.at.1, format!("lifetime `{name}` is not declared; declare it after the name of the function"), fix));
    }
    let class = |i: usize| params[i].iter().copied().find(|l| !is_static(*l));
    for i in 0..params.len() {
        let Some(l) = class(i) else { continue };
        let all = || params[i].iter().filter(|l| !is_static(**l));
        h.mixed |= (all().count() > 1 && all().any(|o| o.hash == ELIDED || o.hash != l.hash)) as u8 * 1 << i;
        h.same[i] = 1 << i;
        if l.hash != ELIDED { for j in 0..params.len() { h.same[i] |= (class(j).is_some_and(|o| o.hash == l.hash) as u8) << j } }
    }
    for l in result {
        h.each.push(0);
        let n = h.each.len() - 1;
        if is_static(*l) { continue }
        if l.hash != ELIDED {
            for i in 0..params.len() { h.each[n] |= (params[i].iter().any(|o| o.hash == l.hash) as u8) << i }
            h.from |= h.each[n];
            if h.from & h.mixed != 0 {
                let m = "the result borrows from a parameter in which there are references of several lifetimes, which is not supported; give them all the same one";
                return diags.push(diag("unsupported", l.at.0, l.at.1, m.into()));
            }
            continue;
        }
        let mut all = params.iter().enumerate().flat_map(|(i, p)| p.iter().map(move |l| (i, *l)));
        let first = all.next();
        let i = match first {
            Some((0, l)) if h.has_self && matches!(h.params[0].ty, Type::Ref(_) | Type::RefMut(_)) => (0, l),
            Some(only) if all.next().is_none() => only,
            _ => {
                let m = if first.is_none() {
                    "this result is a reference, but there is no parameter that it could borrow from; return the value itself, such as a `String`"
                } else {
                    "this result is a reference, and nothing says which parameter it borrows from; name the lifetime, as in `fn f<'a>(a: &'a str, b: &str) -> &'a str`"
                };
                return diags.push(diag("missing-lifetime", l.at.0, l.at.1, m.into()));
            }
        };
        if !is_static(i.1) { h.each[n] = 1 << i.0 }
        h.from |= h.each[n];
    }
    if h.each.iter().all(|e| *e == h.from) { h.each.clear() }
}

/// Names that Rust resolves to enum variants, and so cannot be bound.
pub fn check_binding(lx: &Lexer, diags: &mut Vec<Diag>) {
    let s = text(lx);
    if s[0] < b'a' && matches!(s, b"None" | b"Some" | b"Ok" | b"Err") {
        let m = format!("`{}` is a standard Rust name that a variable cannot replace", shown(s));
        diags.push(diag("reserved-name", lx.start, lx.end, m));
    }
}

/// A type. Unsupported ones are reported, skipped, and give None.
/// `generic`: a `<` after the name belongs to the type.
/// The lifetimes of the references in it go into `lives`, or if that is None cannot
/// have names.
pub fn ty(lx: &mut Lexer, diags: &mut Vec<Diag>, generic: bool, owner: Option<&str>, nest: u32, mut lives: Option<&mut Vec<Life>>) -> Option<Type> {
    let (start, end) = (lx.start, lx.end);
    if nest > MAX_TYPE_NEST {
        diags.push(diag("too-deep", start, end, "this type is nested too deeply".into()));
        skip_type(lx);
        return None;
    }
    let what = match lx.tok {
        T::Ident => {
            let s = text(lx);
            lx.next();
            if (s == b"Option" || s == b"Result") && lx.tok == T::Lt {
                let mut parts = vec![];
                let count = if s == b"Option" { 1 } else { 2 };
                while parts.len() < count {
                    if parts.len() == 1 && lx.tok != T::Comma {
                        diags.push(diag("missing-type", start, lx.end, "`Result` needs the types of its value and its error, as in `Result<i32, String>`".into()));
                        break;
                    }
                    lx.next();
                    let Some(t) = ty(lx, diags, true, owner, nest + 1, lives.as_deref_mut()) else { break };
                    parts.push(t);
                }
                if parts.len() < count { skip_type(lx); if lx.tok == T::Gt { lx.next() } return None }
                if lx.tok == T::Comma { lx.next() }
                if !lx.close_angle() { diags.push(unexpected(lx, "`>`")); return None }
                let last = parts.pop()?;
                return Some(match parts.pop() { Some(t) => Type::Result(Box::new((t, last))), None => Type::Option(Box::new(last)) });
            }
            if s == b"Vec" && lx.tok == T::Lt {
                lx.next();
                let elem = ty(lx, diags, true, owner, nest + 1, lives);
                if elem.is_some() && lx.close_angle() { return Some(Type::Vec(Box::new(elem?))) }
                if elem.is_some() { diags.push(unexpected(lx, "`>`")) } else { skip_type(lx); if lx.tok == T::Gt { lx.next() } }
                return None;
            }
            if lx.tok != T::PathSep && !(generic && lx.tok == T::Lt) {
                return match s {
                    b"Option" | b"Result" => {
                        let m = if s == b"Option" { "`Option` needs the type of its value, as in `Option<i32>`" } else { "`Result` needs the types of its value and its error, as in `Result<i32, String>`" };
                        diags.push(diag("missing-type", start, end, m.into()));
                        None
                    }
                    b"String" => Some(Type::String),
                    b"str" => Some(Type::Str),
                    b"Vec" => {
                        diags.push(diag("missing-type", start, end, "`Vec` needs the type of its elements, as in `Vec<i32>`".into()));
                        None
                    }
                    _ => Some(prim(s).map_or_else(|| Type::Named(shown(s).into()), Type::Prim)),
                };
            }
            while lx.tok == T::PathSep { lx.next(); if lx.tok == T::Ident { lx.next() } }
            let name = shown(&lx.src[start as usize..lx.prev_end as usize]);
            if let Some(i) = FAULTS.iter().position(|f| *f == name) { return Some(Type::Fault(i as u8)) }
            skip_type(lx);
            let name = shown(&lx.src[start as usize..lx.prev_end as usize]);
            diags.push(diag("unsupported", start, lx.prev_end, format!("type `{name}` is not supported")));
            return None;
        }
        T::SelfType => {
            lx.next();
            if owner.is_none() { diags.push(diag("unknown-type", start, end, "`Self` is only allowed inside `impl`".into())) }
            return owner.map(|o| Type::Named(o.into()));
        }
        T::Underscore if lx.open => { lx.next(); return Some(Type::Open) }
        T::LParen => {
            lx.next();
            if lx.tok == T::RParen { lx.next(); return Some(Type::Prim(Prim::Unit)) }
            let (mut parts, mut commas) = (vec![], 0);
            loop {
                parts.push(ty(lx, diags, true, owner, nest + 1, lives.as_deref_mut())?);
                if lx.tok == T::Comma { lx.next(); commas += 1 } else if lx.tok != T::RParen { diags.push(unexpected(lx, "`,` or `)`")); return None }
                if lx.tok == T::RParen { break }
            }
            lx.next();
            // `(i32)` is only an `i32`.
            if commas == 0 { return parts.pop() }
            return Some(Type::Tuple(parts.into()));
        }
        T::And => {
            let mut l = Life { hash: ELIDED, at: (start, end) };
            lx.next();
            if lx.tok == T::Lifetime {
                l = life(lx);
                if is_static(l) {
                    lx.next();
                    if let Some(lives) = lives { lives.push(l) }
                    if lx.tok == T::Ident && text(lx) == b"str" { lx.next(); return Some(Type::StaticStr) }
                    diags.push(diag("unsupported", start, lx.end, "of the types with `'static`, only `&'static str` is supported".into()));
                    skip_type(lx);
                    return None;
                }
                if lives.is_none() {
                    diags.push(diag("unsupported", lx.start, lx.end, "lifetimes are only supported in the signature of a function; leave it out".into()));
                    skip_type(lx);
                    return None;
                }
                lx.next();
            }
            if let Some(lives) = &mut lives { lives.push(l) }
            let mutable = lx.tok == T::Mut;
            if mutable { lx.next() }
            let inner = Box::new(ty(lx, diags, generic, owner, nest + 1, lives)?);
            return Some(if mutable { Type::RefMut(inner) } else { Type::Ref(inner) });
        }
        T::LBracket => {
            lx.next();
            let elem = ty(lx, diags, true, owner, nest + 1, lives);
            if elem.is_some() && lx.tok == T::RBracket {
                lx.next();
                return Some(Type::Slice(Box::new(elem?)));
            }
            if lx.tok != T::Semi {
                if elem.is_some() { diags.push(unexpected(lx, "`;` or `]`")) }
                while !matches!(lx.tok, T::Eof | T::Bad | T::RBracket | T::LBrace | T::RBrace) { lx.next() }
                if lx.tok == T::RBracket { lx.next() }
                return None;
            }
            lx.next();
            let from = lx.start;
            let mut depth = 0;
            while !matches!(lx.tok, T::Eof | T::Bad) && !(lx.tok == T::RBracket && depth == 0) {
                match lx.tok {
                    T::LParen | T::LBracket | T::LBrace => depth += 1,
                    T::RParen | T::RBracket | T::RBrace => depth -= 1,
                    _ => {}
                }
                if depth < 0 { break }
                lx.next();
            }
            let to = lx.prev_end;
            if lx.tok != T::RBracket || to <= from {
                if elem.is_some() { diags.push(unexpected(lx, if to <= from { "a length" } else { "`]`" })) }
                return None;
            }
            lx.next();
            let len = &lx.src[from as usize..to as usize];
            let len = match simple_const(Prim::Usize as Tv, len) { Some(n) => Len::Value(n), None => Len::Text(shown(len).into()) };
            return Some(Type::Array(Box::new((elem?, len))));
        }
        T::AndAnd => "references to references are not supported",
        T::Star => "raw pointers are not supported",
        T::Not => "the type `!` is not supported",
        T::Underscore => "the type `_` is not supported; leave the type out",
        T::Fn | T::OtherKw | T::ItemKw | T::Impl | T::For => "this kind of type is not supported",
        _ => { diags.push(unexpected(lx, "a type")); return None }
    };
    lx.next();
    skip_type(lx);
    diags.push(diag("unsupported", start, lx.prev_end.max(end), what.into()));
    None
}

/// Skip the rest of a type we do not support: up to `,` `)` `=` `;` `{` outside brackets.
fn skip_type(lx: &mut Lexer) {
    let mut depth = 0i32;
    loop {
        match lx.tok {
            T::Eof | T::Bad | T::LBrace | T::RBrace => return,
            T::Comma | T::Eq | T::RParen | T::RBracket if depth <= 0 => return,
            T::Semi if depth <= 0 => return,
            T::LParen | T::LBracket | T::Lt => depth += 1,
            T::RParen | T::RBracket | T::Gt => depth -= 1,
            T::Shr => depth -= 2,
            _ => {}
        }
        lx.next();
    }
}

/// Where a field stands, or a variant and its number.
pub struct FieldAt { pub name: (u32, u32), pub ty: (u32, u32) }

/// The rest of a struct or enum after the keyword, which ends just after its `}`.
/// None after an error that left the lexer somewhere inside. The name's place
/// goes into `name`, and those of the fields and variants into `at`.
pub fn struct_decl(lx: &mut Lexer, diags: &mut Vec<Diag>, choice: bool, traits: u8, name: &mut (u32, u32), at: &mut Vec<FieldAt>) -> Option<StructSig> {
    let kind = if choice { "enum" } else { "struct" };
    if lx.tok != T::Ident { diags.push(unexpected(lx, if choice { "an enum name" } else { "a struct name" })); return None }
    *name = (lx.start, lx.end);
    if prim(text(lx)).is_some() || matches!(text(lx), b"str" | b"String" | b"Vec" | b"Option" | b"Result" | b"std" | b"core") {
        diags.push(diag("reserved-name", lx.start, lx.end, format!("`{}` is the name of a built-in type", shown(text(lx)))));
    }
    let own = shown(text(lx));
    lx.next();
    let what = match lx.tok {
        T::LBrace => String::new(),
        T::Lt => format!("generic {kind}s are not supported"),
        T::LParen if !choice => "structs without field names are not supported; write `struct Name { field: Type }`".into(),
        T::Semi if !choice => "structs without braces are not supported; write `struct Name {}`".into(),
        T::OtherKw => "`where` clauses are not supported".into(),
        _ => { diags.push(unexpected(lx, "`{`")); return None }
    };
    if !what.is_empty() { diags.push(diag("unsupported", lx.start, lx.end, what)); return None }
    let mut sig = StructSig {
        fields: vec![], variants: None, clone: traits & CLONE != 0, copy: traits & COPY != 0, debug: traits & DEBUG != 0, eq: traits & EQ != 0,
        total: traits & TOTAL != 0,
    };
    if !choice { sig.fields = fields(lx, diags, &own, T::RBrace, at)?; return Some(sig) }
    lx.next();
    let mut variants = vec![];
    while documented(lx, diags, "variant", T::RBrace)? {
        if lx.tok != T::Ident { diags.push(unexpected(lx, "the name of a variant")); return None }
        let (name, start) = (shown(text(lx)), (lx.start, lx.end));
        lx.next();
        at.push(FieldAt { name: start, ty: start });
        let place = at.len() - 1;
        let before = diags.len();
        let (form, fields) = match lx.tok {
            T::LParen => (Form::Tuple, values(lx, diags, &own, T::RParen, at)?),
            T::LBrace => (Form::Named, values(lx, diags, &own, T::RBrace, at)?),
            _ => (Form::Plain, vec![]),
        };
        let mut number = None;
        if lx.tok == T::Eq {
            lx.next();
            let from = lx.start;
            let mut depth = 0;
            while !matches!(lx.tok, T::Eof | T::Bad) && (depth > 0 || !matches!(lx.tok, T::Comma | T::RBrace)) {
                match lx.tok { T::LParen | T::LBracket | T::LBrace => depth += 1, T::RParen | T::RBracket | T::RBrace => depth -= 1, _ => {} }
                lx.next();
            }
            if lx.prev_end <= from { diags.push(unexpected(lx, "a number")); return None }
            at[place].ty = (from, lx.prev_end);
            let expr = &lx.src[from as usize..lx.prev_end as usize];
            number = Some(simple_const(ISIZE, expr).map_or_else(|| ConstValue::Text(shown(expr).into()), ConstValue::Bits));
        }
        variants.push(VariantSig { name: name.into(), form, fields, number });
        if !separated(lx, diags, before, "variants", T::RBrace) { return None }
    }
    if variants.is_empty() { diags.push(diag("unsupported", name.0, name.1, "an enum without variants is not supported, since it can have no value".into())) }
    lx.next();
    sig.variants = Some(variants);
    Some(sig)
}

/// The fields of a variant, which cannot say that they are public.
fn values(lx: &mut Lexer, diags: &mut Vec<Diag>, own: &str, close: T, at: &mut Vec<FieldAt>) -> Option<Vec<FieldSig>> {
    let from = at.len();
    let list = fields(lx, diags, own, close, at)?;
    for (_, at) in list.iter().zip(&at[from..]).filter(|f| f.0.public) {
        let m = format!("everything in an enum is as public as the enum itself; leave out the `pub` before `{}`", shown(&lx.src[at.name.0 as usize..at.name.1 as usize]));
        diags.push(diag("syntax", at.name.0, at.name.1, m));
    }
    Some(list)
}

/// After a field or variant: a comma, or the end of them.
fn separated(lx: &mut Lexer, diags: &mut Vec<Diag>, before: usize, what: &str, close: T) -> bool {
    if lx.tok == T::Comma { lx.next(); return true }
    if lx.tok == close { return true }
    if diags.len() == before {
        let mut d = unexpected(lx, if close == T::RParen { "`,` or `)`" } else { "`,` or `}`" });
        if lx.tok == T::Semi { d.fix = Some(Fix { description: format!("separate {what} with `,`"), start: lx.start, end: lx.end, replacement: ",".into() }) }
        diags.push(d);
    }
    false
}
/// Pass over doc comments. Is there another field or variant after them? None after an error.
fn documented(lx: &mut Lexer, diags: &mut Vec<Diag>, what: &str, close: T) -> Option<bool> {
    let mut doc = None;
    while lx.tok == T::OuterDoc { doc = Some((lx.start, lx.end)); lx.next() }
    if lx.tok == T::Hash {
        diags.push(diag("unsupported", lx.start, lx.end, format!("attributes on {what}s are not supported")));
        return None;
    }
    if lx.tok != close { return Some(true) }
    if let Some((s, e)) = doc { diags.push(diag("doc-comment", s, e, format!("this doc comment has no {what} after it"))) }
    Some(false)
}

/// The fields in `{ x: i32 }` or `(i32)`, up to just after what closes them.
fn fields(lx: &mut Lexer, diags: &mut Vec<Diag>, own: &str, close: T, at: &mut Vec<FieldAt>) -> Option<Vec<FieldSig>> {
    lx.next();
    let mut fields: Vec<FieldSig> = Vec::new();
    while documented(lx, diags, "field", close)? {
        let public = lx.tok == T::Pub;
        if public { lx.next(); restricted(lx, diags) }
        let mut field = (lx.start, lx.end);
        let mut s = std::borrow::Cow::from(fields.len().to_string());
        if close == T::RBrace {
            if lx.tok != T::Ident { diags.push(unexpected(lx, "a field name")); return None }
            s = shown(text(lx));
            lx.next();
            if lx.tok != T::Colon { diags.push(unexpected(lx, "`:` and a type")); return None }
            lx.next();
        }
        let start = lx.start;
        let before = diags.len();
        let ty = ty(lx, diags, true, Some(own), 0, None);
        if close == T::RParen { field = (start, lx.prev_end) }
        at.push(FieldAt { name: field, ty: (start, lx.prev_end) });
        fields.push(FieldSig { name: s.into(), ty: ty.unwrap_or_default(), public });
        if !separated(lx, diags, before, "fields", close) { return None }
    }
    lx.next();
    Some(fields)
}

#[derive(Default)]
pub struct ConstAt { pub name: (u32, u32), pub hash: u32, pub ty: (u32, u32), pub expr: (u32, u32) }

/// The rest of a constant after `const`, which ends just after its `;`.
pub fn const_decl(lx: &mut Lexer, diags: &mut Vec<Diag>, owner: Option<&str>, at: &mut ConstAt) -> Option<ConstSig> {
    let before = diags.len();
    if lx.tok == T::Underscore {
        diags.push(diag("unsupported", lx.start, lx.end, "constants without a name are not supported".into()));
        return None;
    }
    if lx.tok != T::Ident { diags.push(unexpected(lx, "a constant name")); return None }
    (at.name, at.hash) = ((lx.start, lx.end), lx.hash);
    check_binding(lx, diags);
    lx.next();
    if lx.tok == T::Eq {
        diags.push(diag("missing-type", at.name.0, at.name.1, "a constant needs its type, as in `const N: usize = 3;`".into()));
        return None;
    }
    if lx.tok != T::Colon { diags.push(unexpected(lx, "`:` and a type")); return None }
    lx.next();
    at.ty.0 = lx.start;
    let ty = ty(lx, diags, true, owner, 0, None);
    at.ty.1 = lx.prev_end;
    if lx.tok != T::Eq { if diags.len() == before { diags.push(unexpected(lx, "`=`")) } return None }
    lx.next();
    at.expr.0 = lx.start;
    let mut depth = 0;
    loop {
        match lx.tok {
            T::Semi if depth == 0 => break,
            T::LParen | T::LBracket | T::LBrace => depth += 1,
            T::RParen | T::RBracket | T::RBrace if depth > 0 => depth -= 1,
            T::Eof | T::Bad | T::RBrace | T::Fn => { diags.push(unexpected(lx, "`;`")); return None }
            _ => {}
        }
        lx.next();
    }
    at.expr.1 = lx.prev_end;
    if at.expr.1 <= at.expr.0 { diags.push(unexpected(lx, "a value")); return None }
    lx.next();
    let ty = ty?;
    let expr = &lx.src[at.expr.0 as usize..at.expr.1 as usize];
    let known = match ty { Type::Prim(p) => simple_const(p as Tv, expr), _ => None };
    Some(ConstSig { ty, value: known.map_or_else(|| ConstValue::Text(shown(expr).into()), ConstValue::Bits) })
}

/// The value of an expression that is only a literal that fits its type, which
/// most constants and lengths are.
fn simple_const(ty: Tv, s: &[u8]) -> Option<u64> {
    let (neg, digits) = match s { [b'-', rest @ ..] => (true, rest), _ => (false, s) };
    if ty == BOOL { return match s { b"true" => Some(1), b"false" => Some(0), _ => None } }
    if !digits.first()?.is_ascii_digit() { return None }
    if ty == Prim::F64 as Tv {
        if !digits.iter().all(|c| c.is_ascii_digit() || *c == b'.') || !digits.contains(&b'.') { return None }
        let v = lex::parse_float(digits).ok()?;
        return Some(if neg { -v } else { v }.to_bits());
    }
    if !is_int_ty(ty) { return None }
    let (v, suffix) = lex::parse_int(digits).ok()?;
    let (max, signed) = limit(ty);
    if !suffix.is_empty() || neg && !signed || v > max + neg as u64 { return None }
    Some(crate::types::mask(ty, if neg { v.wrapping_neg() } else { v }))
}
