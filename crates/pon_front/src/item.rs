//! The parts of items that are not code: attributes, signatures, fields and
//! variants, constants and written types. `scan` and `lower_fn` share them.
use crate::certain::{CUT, FORBIDS, PANICS, TOO_LARGE, UNSAFE, UNSAFE_OPS};
use crate::lex::{self, Lexer, T};
use crate::marks;
use crate::modules::{Modules, SEP};
use crate::types::{BOOL, Tv, is_int_ty, limit};
use crate::written::{ANON, FIRST, Of, Scope, generics, ty, where_clauses};
use crate::{AliasSig, ConstSig, ConstValue, FieldSig, FnSig, Form, Known, Prim, StructSig, Type, VariantSig, diag, diag_fix};
use pon_ir::{Diag, Fix};
use std::sync::Arc;

const PRIMS: [(&str, Prim); 17] = [
    ("()", Prim::Unit), ("bool", Prim::Bool), ("i32", Prim::I32), ("u32", Prim::U32), ("i64", Prim::I64), ("u64", Prim::U64),
    ("usize", Prim::Usize), ("i8", Prim::I8), ("u8", Prim::U8), ("i16", Prim::I16), ("u16", Prim::U16), ("f64", Prim::F64),
    ("isize", Prim::Isize), ("char", Prim::Char), ("f32", Prim::F32), ("i128", Prim::I128), ("u128", Prim::U128),
];
/// Name of a primitive type given its number.
pub fn prim_name(t: Tv) -> &'static str { PRIMS.get(t as usize).map_or("!", |p| p.0) }
pub fn prim_of(t: Tv) -> Option<Prim> { PRIMS.get(t as usize).map(|p| p.1) }

pub fn prim(s: &[u8]) -> Option<Prim> {
    Some(match s {
        b"i32" => Prim::I32, b"u32" => Prim::U32, b"i64" => Prim::I64, b"u64" => Prim::U64, b"usize" => Prim::Usize,
        b"bool" => Prim::Bool, b"f64" => Prim::F64, b"f32" => Prim::F32, b"u8" => Prim::U8, b"i8" => Prim::I8, b"i16" => Prim::I16, b"u16" => Prim::U16,
        b"isize" => Prim::Isize, b"char" => Prim::Char, b"i128" => Prim::I128, b"u128" => Prim::U128, _ => return None,
    })
}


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
pub struct Header<'a> {
    pub name: (u32, u32), pub hash: u32, pub params: Vec<Param>, pub ret: Type, pub ret_at: (u32, u32), pub has_self: bool, pub typed: bool,
    /// The lifetimes and type parameters, to begin with those of what is around it.
    pub scope: Scope<'a>,
    /// It is in a trait, where a `;` can stand instead of the body.
    pub may_end: bool,
    /// It is a constant of a trait or `impl`, which has a value instead of parameters and a body.
    pub constant: bool,
}

/// What the attributes before an item say.
#[derive(Default, Clone, Copy)]
pub struct Attrs { pub test: bool, pub inline: bool, pub derive: Option<(u32, u32)>, pub clone_at: Option<(u32, u32)>, pub traits: u16, /** `Clone` is derived after `Copy`, or together with it. */ pub copied: bool, pub open: Open, pub testing: bool, pub repr: Repr,
    /// It begins with `unsafe`.
    pub danger: bool,
    /// `#[ignore]`: a test that runs only when asked for.
    pub ignored: bool,
    /// `#[should_panic]`, and the text that the message must have in it, or an empty place.
    pub panics: Option<(u32, u32)>,
    pub deprecated: bool,
    /// `#[track_caller]`
    pub tracked: bool,
    /// See `Item::allows`.
    pub allows: u16,
    /// What an attribute says is no error, whatever others say of it.
    pub allowing: u16,
    /// The place of `#[non_exhaustive]`.
    pub unfinished: Option<(u32, u32)>,
}
impl Attrs {
    /// Do they say nothing but what matters to warnings, tools and readers?
    pub fn harmless(&self) -> bool { !self.test && !self.inline && !self.tracked && !self.testing && !self.ignored && self.derive.is_none() && self.repr.at.is_none() && self.panics.is_none() && self.unfinished.is_none() }
}
/// What `#[repr(..)]` says of a type. Only the type of the numbers of an enum changes what a program does.
#[derive(Default, Clone, Copy)]
pub struct Repr { pub at: Option<(u32, u32)>, number: Option<Prim>, hints: u8 }
impl Repr {
    /// For `StructSig::repr`.
    fn said(&self) -> u8 { if self.at.is_none() { 0 } else { SAID | self.hints | if self.number.is_some() { NUMBER } else { 0 } } }
    pub(crate) fn is_transparent(&self) -> bool { self.hints & CLEAR != 0 }
}
/// The hints of `Repr`: `C`, `Rust`, `transparent` and `align(..)`.
const HINTS: [&[u8]; 4] = [b"C", b"Rust", b"transparent", b"align"];
pub(crate) const C: u8 = 1;
const RUST: u8 = 2;
const CLEAR: u8 = 4;
pub(crate) const ALIGN: u8 = 8;
pub(crate) const NUMBER: u8 = 16;
const SAID: u8 = 32;
/// From where something can be seen: only its own module, everywhere, everywhere in the program, or so many modules further out.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Open { #[default] No, All, File, Up(u8) }
impl Open {
    pub fn up(self) -> u8 { match self { Open::No => 0, Open::Up(n) => n, Open::File => crate::IN_CRATE, Open::All => crate::OPEN } }
}

#[inline(always)]

pub fn text<'a>(lx: &Lexer<'a>) -> &'a [u8] { &lx.src[lx.start as usize..lx.end as usize] }
fn shown(s: &[u8]) -> std::borrow::Cow<'_, str> { String::from_utf8_lossy(s) }

#[cold]
pub fn unexpected(lx: &Lexer, wanted: &str) -> Diag {
    let (s, e) = (lx.start, lx.end);
    match lx.tok {
        T::Bad => diag(lx.bad.code, s, e, lx.bad.msg.into()),
        T::Eof => diag("syntax", s, e, format!("expected {wanted}, found the end of the text")),
        T::Open | T::Close | T::Defined => {
            let what = match lx.tok { T::Open => "something that a macro got or gives as a whole", T::Close => "the end of what a macro puts here", _ => "a macro" };
            diag("syntax", s, e, format!("expected {wanted}, found {what}"))
        }
        T::OuterDoc | T::InnerDoc => {
            let d = "a doc comment is not allowed here; use a plain comment".into();
            let fix = lx.src[s as usize..].starts_with(b"//").then(|| Fix {
                description: "use a plain comment".into(), start: s, end: s + 3, replacement: "//".into(),
            });
            diag_fix("doc-comment", s, e, d, fix)
        }
        T::Hash => diag("unsupported", s, e, "this attribute is not supported here; leave it out (`#[cfg(..)]` and those that only change warnings, such as `#[allow(..)]`, are supported)".into()),
        t => {
            let reserved = t >= T::As && t <= T::OtherKw && wanted.ends_with("name");
            let word = if reserved { "the reserved word " } else { "" };
            diag("syntax", s, e, format!("expected {wanted}, found {word}`{}`", shown(text(lx))))
        }
    }
}

/// `#![..]` about warnings, or documentation, where the items of a file or in braces begin. False if there is something else.
#[cold]
pub fn inner_attribute(lx: &mut Lexer, attrs: &mut Attrs) -> bool {
    let before = lx.clone();
    lx.next();
    let is = lx.tok == T::Not && { lx.next(); lx.tok == T::LBracket } && {
        lx.next();
        (is_level(text(lx)) || text(lx) == b"doc") && harmless(lx, &mut vec![], attrs) && lx.tok == T::RBracket
    };
    if is { lx.next() } else { *lx = before }
    is
}

/// `#[..]` with `#` as the current token. False after an error.
pub fn attribute(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs) -> bool {
    let start = lx.start;
    lx.next();
    if lx.tok != T::LBracket {
        diags.push(if lx.tok == T::Not {
            diag("unsupported", start, lx.end, "this `#![..]` is not supported; leave it out (those that only change warnings, such as `#![allow(..)]`, are supported)".into())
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
    let mut msg = "only `#[test]`, `#[inline]`, `#[inline(never)]`, `#[inline(always)]`, `#[allow(..)]`, `#[derive(..)]`, `#[repr(..)]`, `#[cfg(test)]`, `#[should_panic]`, `#[ignore]`, `#[track_caller]` and those for warnings and documentation, such as `#[must_use]`, are supported; other attributes have no replacement";
    if name == b"path" { msg = "`#[path = ..]` is not supported; leave it out, and put the file where `mod name;` looks for it, which is `name.rs` or `name/mod.rs`" }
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
    } else if name == b"track_caller" {
        lx.next();
        (ok, attrs.tracked) = (true, true);
    } else if name == b"should_panic" {
        lx.next();
        let mut text = Some((0, 0));
        if lx.tok == T::LParen {
            lx.next();
            ok = text_word(lx) == b"expected";
            lx.next();
            if ok { text = given(lx, diags) }
            if lx.tok == T::Comma { lx.next() }
            ok &= lx.tok == T::RParen;
            lx.next();
        } else if lx.tok == T::Eq { (ok, text) = (true, given(lx, diags)) } else { ok = true }
        ok &= text.is_some() && attrs.panics.is_none();
        attrs.panics = text;
        msg = "expected `#[should_panic]` or `#[should_panic(expected = \"part of the message\")]`, once";
    } else if harmless(lx, diags, attrs) {
        ok = true;
    } else if name == b"cfg" {
        lx.next();
        msg = "this condition is not one that Pon can read; write it with names and texts in plain quotes, as in `#[cfg(target_os = \"linux\")]`";
        if lx.tok == T::LParen {
            lx.next();
            match condition(lx, 0).filter(|_| lx.tok == T::RParen) {
                Some([program, true]) => { lx.next(); (ok, attrs.testing) = (true, attrs.testing | !program) }
                Some(_) => msg = "what is there only without tests is not supported; leave out `#[cfg(not(test))]`, and give what is only for tests another name",
                None => {}
            }
        }
    } else if name == b"repr" {
        match representation(lx, &mut attrs.repr) { Ok(()) => ok = true, Err(m) => msg = m }
        attrs.repr.at.get_or_insert((start, lx.end));
    } else if name == b"derive" {
        lx.next();
        ok = lx.tok == T::LParen;
        if ok { lx.next() }
        let before = attrs.traits;
        while ok && lx.tok != T::RParen {
            let bit = Known::NAMES[..Known::Display as usize].iter().position(|n| n.as_bytes() == text(lx)).map_or(0, |i| 1 << i);
            if bit == 0 {
                ok = false;
                msg = "only `Clone`, `Copy`, `Debug`, `Default`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash` can be derived; write an `impl` by hand instead";
            } else if attrs.traits & bit != 0 {
                diags.push(diag("duplicate-name", lx.start, lx.end, format!("`{}` is derived twice", shown(text(lx)))));
            } else if bit == Known::Clone.bit() {
                let line_start = lx.src[..lx.start as usize].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
                let before = &lx.src[line_start..lx.start as usize];
                // Of what macros made, `Map` counts the characters.
                let col = if lx.marked { String::from_utf8_lossy(before).chars().count() as u32 } else { crate::columns::count(before) } + 1;
                attrs.clone_at = Some((lx.nl, col));
            }
            attrs.traits |= bit;
            if ok { lx.next() }
            if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { ok = false }
        }
        // rustc only knows of the `Copy` in this attribute and those before it.
        attrs.copied |= attrs.traits & !before & Known::Clone.bit() != 0 && attrs.traits & Known::Copy.bit() != 0;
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
pub enum Start { Fn, ConstFn, Struct, Enum, Const, Static, Impl, Trait, Type, Use, Mod }

/// `[pub]` and the keyword of an item, leaving the lexer after it and `line`
/// set to its 1-based line. On failure, reports it and leaves the offending
/// token current. `inside`: in an `impl` block. `module`: the path of the one that it stands in, unless what is after `pub` was read before.
pub fn item_start(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs, line: &mut u32, inside: bool, module: Option<&str>) -> Option<Start> {
    if lx.tok == T::Pub {
        let at = (lx.start, lx.end);
        lx.next();
        attrs.open = restricted(lx, diags, module);
        if lx.tok == T::Impl { diags.push(diag("syntax", at.0, at.1, "`impl` cannot be `pub`".into())) }
    }
    // `const unsafe fn` too.
    let constant = lx.tok == T::Const && lx.src[lx.end as usize..].trim_ascii_start().strip_prefix(b"unsafe").is_some_and(|r| r.first().is_some_and(|c| *c <= b' '));
    if constant { lx.next() }
    if lx.tok == T::OtherKw && text(lx) == b"unsafe" {
        let before = lx.clone();
        lx.next();
        if lx.tok == T::Fn || !constant && !inside && lx.tok == T::Impl { attrs.danger = true } else { *lx = before }
    }
    if constant && attrs.danger { *line = lx.nl + 1; lx.next(); return Some(Start::ConstFn) }
    let found = match lx.tok {
        T::Fn => Some(Start::Fn),
        T::Const => Some(Start::Const),
        T::ItemKw if !inside && text(lx) == b"static" => Some(Start::Static),
        T::Struct if !inside => Some(Start::Struct),
        T::ItemKw => match text(lx) { b"enum" if !inside => Some(Start::Enum), b"trait" if !inside => Some(Start::Trait), b"type" => Some(Start::Type), b"use" if !inside => Some(Start::Use), b"mod" if !inside => Some(Start::Mod), _ => None },
        T::Impl if !inside => Some(Start::Impl),
        _ => None,
    };
    if found.is_some() {
        *line = lx.nl + 1;
        lx.next();
        if found == Some(Start::Const) && lx.tok == T::Fn { lx.next(); return Some(Start::ConstFn) }
        return found;
    }
    let word = shown(text(lx)).into_owned();
    let (s, e) = (lx.start, lx.end);
    let wanted = if inside { "a function or constant" } else { "a function, struct, enum, trait, impl, constant or static" };
    diags.push(match lx.tok {
        T::ItemKw | T::OtherKw if word == "unsafe" => diag("unsupported", s, e, "`unsafe` is only supported for blocks, functions and `impl`".into()),
        T::ItemKw | T::OtherKw if word == "async" => diag("unsupported", s, e, "`async` is not supported; Pon has no async runtime, so write ordinary synchronous functions instead".into()),
        T::ItemKw | T::OtherKw if word == "extern" && lx.src[e as usize..].trim_ascii_start().starts_with(b"crate") => diag("unsupported", s, e, "`extern crate` is not supported; leave it out, and write `std` where `alloc` stands".into()),
        T::ItemKw | T::OtherKw if word == "extern" => diag("unsupported", s, e, "`extern` is not supported; Pon has no FFI or C ABI, so there is no replacement".into()),
        T::ItemKw | T::OtherKw | T::Struct | T::Impl if inside => diag("unsupported", s, e, format!("`{word}` is not supported inside `impl`")),
        T::ItemKw | T::OtherKw => diag("unsupported", s, e, match &*word {
            "union" => "`union` is not supported; use an `enum` instead".into(),
            _ => format!("`{word}` items are not supported; only functions, structs, enums, traits, impl blocks, types, constants, statics, `use` and `mod` are"),
        }),
        T::Ident if word == "macro_rules" => diag("unsupported", s, e, "macro definitions are not supported; write a function or write the code out".into()),
        T::RBrace => diag("unexpected-close-brace", s, e, "this `}` closes nothing".into()),
        T::Bad | T::Eof | T::OuterDoc | T::InnerDoc => unexpected(lx, wanted),
        _ => diag("expected-item", s, e, format!("expected {wanted}, found `{word}`")),
    });
    None
}

/// After `pub`: skips `(crate)` and the like, and says what it means in `module`.
fn restricted(lx: &mut Lexer, diags: &mut Vec<Diag>, module: Option<&str>) -> Open {
    if lx.tok != T::LParen { return Open::All }
    let (before, start) = (lx.clone(), lx.start);
    lx.next();
    let path = text(lx) == b"in";
    // The type of a field can begin with a parenthesis too.
    if !path && (!matches!(lx.tok, T::Up | T::SelfValue) || { let mut then = lx.clone(); then.next(); then.tok != T::RParen }) { *lx = before; return Open::All }
    if path { lx.next() }
    let found = modules_out(lx, module);
    let open = match found {
        Ok(open) if lx.tok == T::RParen => { lx.next(); return open }
        Ok(_) => { diags.push(unexpected(lx, "`)`")); Open::No }
        Err(m) => { diags.push(diag("syntax", start, lx.end, m.into())); Open::No }
    };
    *lx = before;
    skip_group(lx);
    open
}
/// `crate`, `self`, `super`, or a path of more of these and names. It must lead to `module` or one around that,
/// by their own names: what a `use` calls them does not count.
fn modules_out(lx: &mut Lexer, module: Option<&str>) -> Result<Open, &'static str> {
    const BEGIN: &str = "after `in`, a path that begins with `crate`, `self` or `super` must stand";
    const OTHER: &str = "this must be the module that it stands in or one around that";
    // A block is no module, and no path leads to one that stands in it.
    let mut around: Vec<&str> = vec![];
    let mut inside = false;
    for m in module.into_iter().flat_map(|m| m.split(SEP)).filter(|m| !m.is_empty()) {
        if m.contains(crate::modules::BLOCK) { inside = true } else { around.push(if std::mem::take(&mut inside) { "" } else { m }) }
    }
    let (mut at, mut named) = (None, false);
    loop {
        let word = text(lx);
        at = Some(match (word, at) {
            (b"crate", None) => 0,
            (b"self", None) => around.len(),
            (b"super", _) if !named => match at.unwrap_or(around.len()) { 0 if module.is_some() => return Err("there is no module around this"), n => n.saturating_sub(1) },
            (_, None) => return Err(BEGIN),
            (_, Some(n)) if lx.tok == T::Ident => {
                named = true;
                if module.is_some() && around.get(n).is_none_or(|m| m.as_bytes() != word) { return Err(OTHER) }
                n + 1
            }
            _ => return Err(OTHER),
        });
        lx.next();
        if lx.tok != T::PathSep { break }
        lx.next();
    }
    let at = at.unwrap_or(0);
    Ok(match around.len().saturating_sub(at) { _ if at == 0 => Open::File, 0 => Open::No, n => Open::Up(n as u8) })
}

/// Everything from the function's name up to, but not including, `{`. Stops at the first
/// syntax error; types that cannot be read are reported and passed over.
pub fn header(lx: &mut Lexer, diags: &mut Vec<Diag>, h: &mut Header) {
    let before = diags.len();
    if lx.tok != T::Ident { return diags.push(unexpected(lx, "a function name")) }
    h.name = (lx.start, lx.end);
    h.hash = lx.hash;
    lx.next();
    h.scope.declare = h.name.1;
    if lx.tok == T::Lt && !generics(lx, diags, &mut h.scope) { return }
    crate::written::no_defaults(diags, &mut h.scope, h.name);
    if lx.tok != T::LParen { return diags.push(unexpected(lx, "`(`")) }
    lx.next();
    h.scope.hidden = 1;
    while lx.tok != T::RParen {
        let mut p = Param { name: (0, 0), hash: 0, ty: Type::default(), ty_at: (0, 0), mutable: false, wild: false, apart: false };
        let start = lx.start;
        // `&self` and `&mut self`
        let by_ref = lx.tok == T::And;
        let mut lt = ANON;
        if by_ref {
            lx.next();
            if lx.tok == T::Lifetime { lt = h.scope.life(lx, diags); lx.next() }
        }
        if lx.tok == T::Mut { p.mutable = true; lx.next() }
        p.name = (lx.start, lx.end);
        p.hash = lx.hash;
        if lx.tok == T::SelfValue {
            let Some(this) = h.scope.self_type() else {
                return diags.push(diag("syntax", lx.start, lx.end, "`self` is only allowed in functions inside `impl`".into()));
            };
            if !h.params.is_empty() { return diags.push(diag("syntax", lx.start, lx.end, "`self` must be the first parameter".into())) }
            let this = Box::new(this);
            p.ty = if !by_ref { *this } else if p.mutable { Type::RefMut(lt, this) } else { Type::Ref(lt, this) };
            p.mutable &= !by_ref;
            p.ty_at = (start, lx.end);
            h.has_self = true;
            lx.next();
            if lx.tok == T::Colon {
                if by_ref { return diags.push(unexpected(lx, "`,` or `)`")) }
                lx.next();
                let start = lx.start;
                let own = std::mem::take(&mut p.ty);
                let Some(t) = ty(lx, diags, true, &mut h.scope, 0) else { return };
                p.ty_at = (start, lx.prev_end);
                let Some(n) = holders(&t, &own) else { return diags.push(odd_self(p.ty_at)) };
                (h.typed, p.ty) = (n > 0, t);
            }
        } else {
            let next = lx.ahead();
            let word = matches!(lx.tok, T::Ident | T::Underscore) && next.starts_with(b":") && !next.starts_with(b"::");
            if by_ref || !word && (matches!(lx.tok, T::LParen | T::LBracket | T::Ident | T::SelfType | T::Open) || lx.tok == T::OtherKw && text(lx) == b"ref") {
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
            if let Some(t) = ty(lx, diags, true, &mut h.scope, 0) { p.ty = t }
            p.ty_at = (start, lx.prev_end);
        }
        if h.params.len() >= 8 {
            diags.push(diag("unsupported", p.name.0, p.name.1, "functions with more than 8 parameters are not supported; group some parameters in a struct or tuple".into()));
        }
        let name = |p: &Param| &lx.src[p.name.0 as usize..p.name.1 as usize];
        let context = |p: &Param| marks::context_of(lx.src, p.name.0);
        if !p.wild && !p.apart && h.params.iter().any(|q| !q.wild && !q.apart && q.hash == p.hash && name(q) == name(&p) && context(q) == context(&p)) {
            diags.push(diag("duplicate-name", p.name.0, p.name.1, format!("parameter `{}` is declared twice", shown(name(&p)))));
        }
        if h.params.len() < 8 { h.params.push(p) }
        if lx.tok == T::Comma {
            lx.next();
        } else if lx.tok != T::RParen {
            if diags.len() == before { diags.push(unexpected(lx, "`,` or `)`")) }
            return;
        }
    }
    lx.next();
    if h.scope.lasts && !h.scope.gen_.types.is_empty() && let Some((i, at)) = crate::written::waits_in_pointer(&h.params, h.scope.this.as_ref()) {
        let name = h.scope.gen_.types.get(i as usize).filter(|n| !n.is_empty()).map_or("impl Trait", |n| n);
        diags.push(diag("unsupported", at.0, at.1, format!("this names a type of `{name}` before a parameter says what `{name}` is, which Rust cannot tell in a call; put this parameter behind that one")));
    }
    if lx.tok == T::Arrow {
        lx.next();
        let start = lx.start;
        h.scope.hidden = 2;
        if let Some(t) = crate::written::result_type(lx, diags, &mut h.scope, 0) { h.ret = t }
        h.ret_at = (start, lx.prev_end);
    }
    h.scope.hidden = 0;
    if !h.scope.uses.is_empty() && diags.len() == before { uses(diags, h) }
    if diags.len() == before { missing_lifetime(diags, h) }
    if !where_clauses(lx, diags, &mut h.scope) { return }
    let fragment = lx.tok == T::Open && crate::marks::group(text(lx)) == crate::marks::Group::Block;
    if lx.tok != T::LBrace && !fragment && !(h.may_end && lx.tok == T::Semi) && diags.len() == before {
        diags.push(unexpected(lx, "`{`"));
    }
}

/// In how many `Box` and `Rc` the type `t` of a `self` has a `this`, perhaps all of it behind a reference.
pub fn holders(t: &Type, this: &Type) -> Option<usize> {
    if t == this { return Some(0) }
    let mut t = match t { Type::Ref(_, t) | Type::RefMut(_, t) => &**t, t => t };
    let mut n = 0;
    while t != this {
        match t { Type::Of(o) if o.args.len() == 1 && o.lives.is_empty() && matches!(crate::written::last(&o.name), "Box" | "Rc") => (t, n) = (&o.args[0], n + 1), _ => return None }
    }
    Some(n)
}
#[cold]
pub fn odd_self(at: (u32, u32)) -> Diag { diag("unsupported", at.0, at.1, "`self` can only be a `Self`, a `Box<Self>` or an `Rc<Self>`, or a reference to one of these".into()) }

impl Header<'_> {
    pub fn sig(&self) -> FnSig {
        let generics = if self.scope.gen_.is_empty() { None } else { Some(Arc::new(self.scope.gen_.clone())) };
        FnSig { params: self.params.iter().map(|p| p.ty.clone()).collect(), ret: self.ret.clone(), has_self: self.has_self, danger: false, typed: self.typed, generics, body: None, fixed: None, tracked: false }
    }
}

/// A lifetime that the result leaves out must be that of `self`, if that is a reference, or else the
/// only one in the parameters. Those of declared types show only when they are looked up, in
/// `Types::elided`.
/// What `use<..>` says of what the result hides. Without it, all lifetimes and types around may be in there. With one
/// lifetime, only that can be; and with none, nothing that is not for ever.
#[cold]
#[inline(never)]
fn uses(diags: &mut Vec<Diag>, h: &mut Header) {
    let g = &mut h.scope.gen_;
    // `'_` is what `&self` leaves out, or the only one that is left out.
    let left_out = h.params.iter().map(|p| p.ty.lifetimes().iter().filter(|l| **l == ANON).count()).sum::<usize>();
    let hides = h.params.iter().any(|p| p.ty.may_hide());
    for u in std::mem::take(&mut h.scope.uses) {
        let mut say = |code, m: String| diags.push(diag(code, u.at.0, u.at.1, m));
        if let Some(i) = (0..g.types.len()).find(|i| u.types.checked_shr(*i as u32).unwrap_or(0) & 1 == 0) {
            let name = if g.types[i].is_empty() { "the one of `impl Trait`; give that a name, as in `<T: Trait>`" } else { &g.types[i] };
            return say("syntax", format!("`use<..>` must name all type parameters, also {}", if g.types[i].is_empty() { name.to_string() } else { format!("`{name}`") }));
        }
        let mut named: Vec<crate::written::Lt> = vec![];
        for b in &g.opaque[u.of as usize] {
            named.extend(&b.lives);
            for t in b.parts() { named.extend(t.lifetimes()) }
        }
        if named.iter().any(|l| (*l < crate::written::BOUND) && *l != crate::written::STATIC && !u.lives.contains(l)) { return say("syntax", "the bounds here name a lifetime that `use<..>` leaves out; add it".into()) }
        let all = (0..g.lives.len()).all(|i| u.lives.contains(&(crate::written::FIRST + i as crate::written::Lt)));
        if all && !hides && (left_out == 0 || left_out == 1 && u.lives.contains(&ANON)) { continue }
        let one = match u.lives[..] { [] => crate::written::STATIC, [l] => l, _ => ANON };
        if !g.types.is_empty() || h.scope.of.is_some() || u.lives.len() > 1 || u.of >= 32 {
            return say("unsupported", "`use<..>` that leaves out a lifetime is only supported in functions without type parameters outside of traits, and with at most one lifetime in it; leave `+ use<..>` out, or return a `Box<dyn Trait>`".into());
        }
        g.lasting.push((Type::Opaque(u.of), one));
        g.exact |= 1 << u.of;
    }
}
fn missing_lifetime(diags: &mut Vec<Diag>, h: &Header) {
    if !h.ret.lifetimes().contains(&ANON) || h.has_self && matches!(h.params[0].ty, Type::Ref(..) | Type::RefMut(..)) { return }
    if h.params.iter().any(|p| p.ty.may_hide() || h.scope.this.as_ref() == Some(&p.ty)) { return }
    let sources = h.params.iter().map(|p| { let mut all = p.ty.lifetimes(); p.ty.only_said(&mut all); crate::written::sources(&all) }).sum();
    if sources != 1 { diags.push(no_lifetime(sources, h.ret_at)) }
}
/// The report that the result has a lifetime which nothing says.
#[cold]
pub fn no_lifetime(sources: usize, at: (u32, u32)) -> Diag {
    let m = if sources == 0 {
        "this result is a reference, but there is no parameter that it could borrow from; return the value itself, such as a `String`"
    } else {
        "this result is a reference, and nothing says which parameter it borrows from; name the lifetime, as in `fn f<'a>(a: &'a str, b: &str) -> &'a str`"
    };
    diag("missing-lifetime", at.0, at.1, m.into())
}

/// Names that Rust resolves to enum variants, and so cannot be bound.
pub fn check_binding(lx: &Lexer, diags: &mut Vec<Diag>) {
    let s = text(lx);
    if s[0] < b'a' && matches!(s, b"None" | b"Some" | b"Ok" | b"Err") {
        let m = format!("`{}` is a standard Rust name that a variable cannot replace", shown(s));
        diags.push(diag("reserved-name", lx.start, lx.end, m));
    }
}

/// Where a field stands, or a variant and its number.
pub struct FieldAt { pub name: (u32, u32), pub ty: (u32, u32) }

/// The rest of a struct or enum after the keyword, which ends just after its `}`.
/// None after an error that left the lexer somewhere inside. The name's place
/// goes into `name`, and those of the fields and variants into `at`. `before`: what comes before it in the name of the item.
/// `module`: as in `item_start`.
pub fn struct_decl<'a>(lx: &mut Lexer, diags: &mut Vec<Diag>, choice: bool, attrs: &Attrs, mods: Option<(&'a Modules, u16)>, before: &str, module: Option<&str>, name: &mut (u32, u32), at: &mut Vec<FieldAt>) -> Option<StructSig> {
    if lx.tok != T::Ident { diags.push(unexpected(lx, if choice { "an enum name" } else { "a struct name" })); return None }
    *name = (lx.start, lx.end);
    if prim(text(lx)).is_some() || matches!(text(lx), b"str" | b"String" | b"Vec" | b"Option" | b"Result" | b"std" | b"core") {
        diags.push(diag("reserved-name", lx.start, lx.end, format!("`{}` is the name of a built-in type", shown(text(lx)))));
    }
    let mut own = shown(text(lx)).into_owned();
    if !before.is_empty() { own.insert_str(0, before) }
    let mut scope = Scope { mods, owner: Some(&own), strict: true, declare: lx.end, ..Scope::default() };
    lx.next();
    if lx.tok == T::Lt {
        if !generics(lx, diags, &mut scope) { return None }
        scope.this = Some(itself(&own, &scope));
    }
    if !where_clauses(lx, diags, &mut scope) { return None }
    let form = match lx.tok {
        T::LParen if !choice => Form::Tuple,
        T::Semi if !choice => Form::Plain,
        T::LBrace => Form::Named,
        _ => { diags.push(unexpected(lx, "`{`")); return None }
    };
    let mut sig = StructSig { fields: vec![], variants: None, form, derives: if attrs.traits == 0 && attrs.derive.is_some() { crate::NOTHING_DERIVED } else { attrs.traits | if attrs.copied { crate::CLONE_COPIES } else { 0 } }, numbers: attrs.repr.number.unwrap_or(Prim::Isize), repr: attrs.repr.said(), generics: None, clone_at: (0, 0) };
    if let (Some((s, e)), Err(m)) = (attrs.repr.at, attrs.repr.fits(choice)) { diags.push(diag("bad-attribute", s, e, m.into())) }
    if !choice {
        if form != Form::Plain { sig.fields = fields(lx, diags, &mut scope, if form == Form::Tuple { T::RParen } else { T::RBrace }, at, Some(module))? }
        if form == Form::Tuple && !where_clauses(lx, diags, &mut scope) { return None }
        if form != Form::Named { if lx.tok != T::Semi { diags.push(unexpected(lx, "`;`")); return None } lx.next() }
        if scope.gen_.types.len() > scope.gen_.numbers.len() { sig.derives &= !crate::CLONE_COPIES }
    if !scope.gen_.is_empty() { sig.generics = Some(Arc::new(scope.gen_)) }
        return Some(sig);
    }
    lx.next();
    let mut variants: Vec<VariantSig> = vec![];
    let mut places = vec![];
    let mut mark = None;
    while documented(lx, diags, "variant", T::RBrace, &mut mark)? {
        let mark = mark.take();
        let usual = mark.is_some();
        if let Some((from, end)) = mark {
            if attrs.traits & Known::Default.bit() == 0 { diags.push(diag("bad-attribute", from, end, "`#[default]` needs `#[derive(Default)]` before the enum".into())) }
            if variants.iter().any(|v| v.usual) { diags.push(diag("bad-attribute", from, end, "only one variant can be the default".into())) }
        }
        if lx.tok != T::Ident { diags.push(unexpected(lx, "the name of a variant")); return None }
        let (name, start) = (shown(text(lx)), (lx.start, lx.end));
        lx.next();
        at.push(FieldAt { name: start, ty: start });
        let place = at.len() - 1;
        places.push(place);
        let before = diags.len();
        let (form, fields) = match lx.tok {
            T::LParen => (Form::Tuple, fields(lx, diags, &mut scope, T::RParen, at, None)?),
            T::LBrace => (Form::Named, fields(lx, diags, &mut scope, T::RBrace, at, None)?),
            _ => (Form::Plain, vec![]),
        };
        if usual && form != Form::Plain { diags.push(diag("bad-attribute", start.0, start.1, "a variant with `#[default]` cannot have fields".into())) }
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
            let expr = marks::bare(&lx.src[from as usize..lx.prev_end as usize]);
            number = Some(simple_const(sig.numbers as Tv, expr).map_or_else(|| ConstValue::Text(shown(expr).into()), ConstValue::Bits));
        }
        variants.push(VariantSig { name: name.into(), form, fields, number, usual });
        if !separated(lx, diags, before, "variants", T::RBrace) { return None }
    }
    let bare = |v: &VariantSig| v.form == Form::Plain;
    if let Some((s, e)) = attrs.repr.at {
        if attrs.repr.hints & CLEAR != 0 && variants.len() > 1 { diags.push(diag("unsupported", s, e, ONE_FIELD.into())) }
        if attrs.repr.hints & C != 0 && attrs.repr.number.is_some() && variants.iter().all(bare) { diags.push(diag("bad-attribute", s, e, "for an enum without values in it, `C` and the type of its numbers exclude each other".into())) }
    }
    if attrs.repr.number.is_none() && !variants.iter().all(bare) && let Some(i) = variants.iter().position(|v| v.number.is_some()) {
        let (s, e) = at[places[i]].ty;
        diags.push(diag("bad-attribute", s, e, "an enum with values in it can give numbers to its variants only if `#[repr(..)]` says of which type they are, as in `#[repr(u8)]`".into()));
    }
    if variants.is_empty() { diags.push(diag("unsupported", name.0, name.1, "an enum without variants is not supported, since it can have no value; there is no direct replacement".into())) }
    lx.next();
    sig.variants = Some(variants);
    if scope.gen_.types.len() > scope.gen_.numbers.len() { sig.derives &= !crate::CLONE_COPIES }
    if !scope.gen_.is_empty() { sig.generics = Some(Arc::new(scope.gen_)) }
    Some(sig)
}

pub(crate) const ONE_FIELD: &str = "with `#[repr(transparent)]`, only a type with at most one field besides `()`, `[u8; 0]` and `PhantomData` is supported; leave `#[repr(transparent)]` out";
/// Read a condition of `#[cfg(..)]` and say whether it holds in a program and among its tests, if it asks for nothing else.
fn condition(lx: &mut Lexer, depth: u32) -> Option<[bool; 2]> {
    let of = text(lx);
    lx.next();
    if of == b"test" { return Some([false, true]) }
    if !matches!(of, b"not" | b"all" | b"any") || lx.tok != T::LParen || depth > 20 { return None }
    lx.next();
    let mut parts = vec![];
    while lx.tok != T::RParen {
        parts.push(condition(lx, depth + 1)?);
        if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { return None }
    }
    lx.next();
    match of {
        b"not" => <[_; 1]>::try_from(parts).ok().map(|[p]| p.map(|b| !b)),
        b"all" => Some([0, 1].map(|i| parts.iter().all(|p| p[i]))),
        _ => Some([0, 1].map(|i| parts.iter().any(|p| p[i]))),
    }
}

fn text_word<'a>(lx: &Lexer<'a>) -> &'a [u8] { if lx.tok == T::Ident { text(lx) } else { b"" } }
/// The place of the text in `= "text"`, which must be a valid one.
fn given(lx: &mut Lexer, diags: &mut Vec<Diag>) -> Option<(u32, u32)> {
    if lx.tok != T::Eq { return None }
    lx.next();
    let at = (lx.start, lx.end);
    if lx.tok != T::Str || lx.src[at.0 as usize] == b'b' { return None }
    if let Err(mut found) = crate::parse::unquoted(lx.src, at) { diags.append(&mut found) }
    lx.next();
    Some(at)
}
/// Is this, with what ends it, an attribute that `harmless` passes over, or one of a few more that say nothing where they
/// may stand? `lx` is behind it then.
pub fn says_nothing(lx: &mut Lexer) -> bool {
    let (name, mut diags) = (text(lx), vec![]);
    let mut next = lx.clone();
    next.next();
    match name {
        b"macro_use" | b"macro_export" | b"track_caller" | b"no_std" => *lx = next,
        b"should_panic" => {
            let listed = next.tok == T::LParen;
            if listed { next.next(); if text_word(&next) != b"expected" { return false } next.next() }
            if (listed || next.tok == T::Eq) && given(&mut next, &mut diags).is_none() { return false }
            if listed { if next.tok == T::Comma { next.next() } if next.tok != T::RParen { return false } next.next() }
            *lx = next;
        }
        b"inline" => {
            if next.tok == T::LParen { next.next(); if !matches!(text(&next), b"always" | b"never") { return false } next.next(); if next.tok != T::RParen { return false } next.next() }
            *lx = next;
        }
        b"diagnostic" => {
            while next.tok == T::PathSep { next.next(); if text_word(&next).is_empty() { return false } next.next() }
            if next.tok == T::LParen { skip_group(&mut next) }
            *lx = next;
        }
        b"crate_type" => {
            if given(&mut next, &mut diags).is_none_or(|at| &lx.src[at.0 as usize..at.1 as usize] != b"\"bin\"") { return false }
            *lx = next;
        }
        // More than Pon allows is only refused later.
        b"recursion_limit" => {
            let Some(at) = given(&mut next, &mut diags) else { return false };
            if !std::str::from_utf8(&lx.src[at.0 as usize + 1..at.1 as usize - 1]).ok().and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 128) { return false }
            *lx = next;
        }
        _ => if !written(lx, &mut diags, &mut Attrs::default()) { return false },
    }
    ends(lx) && diags.is_empty()
}
/// Which errors of `certain` does an attribute name that says what is one? `lx` is at its name.
pub fn levels(mut lx: Lexer) -> u16 {
    if !is_level(text(&lx)) { return 0 }
    let (mut of, mut depth) = (0, 0u32);
    lx.next();
    while !matches!(lx.tok, T::Eof | T::Bad) {
        match lx.tok { T::LParen => depth += 1, T::RParen => depth = depth.saturating_sub(1), T::Ident => of |= lint(text(&lx)), _ => {} }
        if depth == 0 { break }
        lx.next();
    }
    of
}
pub fn is_level(name: &[u8]) -> bool { matches!(name, b"allow" | b"warn" | b"expect" | b"deny" | b"forbid") }
pub fn lint(name: &[u8]) -> u16 {
    match name {
        b"arithmetic_overflow" => TOO_LARGE, b"unconditional_panic" => PANICS, b"overflowing_literals" => CUT, b"unsafe_code" => UNSAFE,
        b"unsafe_op_in_unsafe_fn" | b"rust_2024_compatibility" => UNSAFE_OPS, _ => 0,
    }
}
/// An attribute ends here, perhaps in `cfg_attr(..)`.
fn ends(lx: &Lexer) -> bool { matches!(lx.tok, T::RBracket | T::Comma | T::RParen) }
/// What `allow(..)` and the like say, from the name of that, on top of what stands around it: see `Item::allows`.
fn lints(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs) -> bool {
    const TOOLS: [&[u8]; 7] = [b"clippy", b"rustfmt", b"rustdoc", b"rustc", b"miri", b"rust_analyzer", b"diagnostic"];
    let name = text(lx);
    let strict = matches!(name, b"deny" | b"forbid");
    lx.next();
    if lx.tok != T::LParen { return false }
    lx.next();
    while lx.tok != T::RParen {
        let first = text_word(lx);
        if first.is_empty() { return false }
        let what = lint(first);
        if strict {
            attrs.allows &= !what;
            if name == b"forbid" { attrs.allows |= what << FORBIDS }
        } else {
            if attrs.allows >> FORBIDS & what != 0 { return false }
            attrs.allows |= what;
            attrs.allowing |= what;
        }
        lx.next();
        // Of what else is an error then, Pon knows too little. What is for other tools is none for rustc.
        if strict && (what == 0 && first != b"reason" || first == b"rust_2024_compatibility") && lx.tok != T::PathSep { return false }
        if first == b"reason" && lx.tok == T::Eq {
            if given(lx, diags).is_none() { return false }
            if lx.tok == T::Comma { lx.next() }
            if lx.tok != T::RParen { return false }
            break;
        }
        if lx.tok == T::PathSep && !TOOLS.contains(&first) { return false }
        while lx.tok == T::PathSep { lx.next(); if text_word(lx).is_empty() { return false } lx.next() }
        if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { return false }
    }
    lx.next();
    true
}
pub fn is_harmless(attribute: &str) -> bool {
    let (mut lx, mut diags) = (Lexer::new(attribute, false), vec![]);
    lx.next();
    harmless(&mut lx, &mut diags, &mut Attrs::default()) && diags.is_empty()
}
/// Pass over the name and what follows of an attribute that is about warnings, of which there are none, or for tools and
/// readers, up to the closing bracket. False if it is another one, or not written as Rust wants it.
#[cold]
fn harmless(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs) -> bool { written(lx, diags, attrs) && lx.tok == T::RBracket }
fn written(lx: &mut Lexer, diags: &mut Vec<Diag>, attrs: &mut Attrs) -> bool {
    let (name, at) = (text(lx), (lx.start, lx.end));
    let known = [&b"allow"[..], b"warn", b"expect", b"deny", b"forbid", b"must_use", b"ignore", b"doc", b"deprecated", b"cold", b"automatically_derived", b"non_exhaustive", b"clippy", b"rustfmt"];
    if !known.contains(&name) { return false }
    if is_level(name) { return lints(lx, diags, attrs) }
    lx.next();
    match name {
        b"must_use" | b"ignore" => {
            if name == b"ignore" { attrs.ignored = true }
            if !ends(lx) && given(lx, diags).is_none() { return false }
        }
        b"doc" if lx.tok == T::LParen => {
            lx.next();
            if !matches!(text(lx), b"hidden" | b"inline") { return false }
            lx.next();
            if lx.tok == T::Comma { lx.next() }
            if lx.tok != T::RParen { return false }
            lx.next();
        }
        b"doc" => if given(lx, diags).is_none() { return false },
        b"deprecated" => {
            if std::mem::replace(&mut attrs.deprecated, true) { return false }
            if lx.tok == T::LParen {
                lx.next();
                let mut seen: Vec<&[u8]> = vec![];
                while lx.tok != T::RParen {
                    let what = text(lx);
                    if !matches!(what, b"since" | b"note") || seen.contains(&what) { return false }
                    seen.push(what);
                    lx.next();
                    if given(lx, diags).is_none() { return false }
                    if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { return false }
                }
                lx.next();
            } else if !ends(lx) && given(lx, diags).is_none() { return false }
        }
        b"clippy" | b"rustfmt" => {
            if lx.tok != T::PathSep { return false }
            while lx.tok == T::PathSep { lx.next(); if text_word(lx).is_empty() { return false } lx.next() }
            if !ends(lx) && given(lx, diags).is_none() { return false }
        }
        _ => if name == b"non_exhaustive" { attrs.unfinished = Some(at) },
    }
    true
}

/// Read what is in the brackets of `#[repr(..)]`, up to the closing one, on top of what another says.
#[cold]
fn representation(lx: &mut Lexer, repr: &mut Repr) -> Result<(), &'static str> {
    const FORM: &str = "expected `#[repr(..)]` with `C`, `Rust`, `transparent`, `align(8)` or a type of whole numbers, such as `u8`";
    lx.next();
    if lx.tok != T::LParen { return Err(FORM) }
    lx.next();
    while lx.tok != T::RParen {
        let hint = text(lx);
        if hint == b"packed" { return Err("`#[repr(packed)]` is not supported; leave it out (Pon does not pack struct fields)") }
        if matches!(hint, b"u128" | b"i128") { return Err("`#[repr(i128)]` and `#[repr(u128)]` are not supported; use `#[repr(i64)]` or `#[repr(u64)]`, or store the value in a field") }
        let number = prim(hint).filter(|p| is_int_ty(*p as Tv));
        let bit = HINTS.iter().position(|h| *h == hint).map_or(0, |i| 1 << i);
        if number.is_none() && bit == 0 { return Err(FORM) }
        let before = repr.hints;
        repr.hints |= bit;
        let numbers = repr.number.is_some() as u8 + number.is_some() as u8;
        if repr.hints & CLEAR != 0 && (before != 0 || numbers > 0) || numbers > 1 || repr.hints & RUST != 0 && (repr.hints & C != 0 || numbers > 0) {
            return Err("these representations exclude each other");
        }
        repr.number = repr.number.or(number);
        lx.next();
        if hint == b"align" {
            if lx.tok != T::LParen { return Err(FORM) }
            lx.next();
            if lx.tok != T::Int { return Err(FORM) }
            let Some(v) = simple_const(Prim::Usize as Tv, text(lx)) else { return Err(FORM) };
            if !v.is_power_of_two() || v > 1 << 29 { return Err("an alignment must be a power of two, and at most 2^29") }
            lx.next();
            if lx.tok == T::Comma { lx.next() }
            if lx.tok != T::RParen { return Err(FORM) }
            lx.next();
        }
        if lx.tok == T::Comma { lx.next() } else if lx.tok != T::RParen { return Err(FORM) }
    }
    lx.next();
    Ok(())
}
impl Repr {
    fn fits(&self, choice: bool) -> Result<(), &'static str> {
        if self.number.is_some() && !choice { return Err("only an enum has numbers, whose type this says") }
        Ok(())
    }
}

/// Pass over `#[default]` before a variant, if it is that and not another attribute.
fn default_mark(lx: &mut Lexer) -> bool {
    lx.next();
    if lx.tok != T::LBracket { return false }
    lx.next();
    if text(lx) != b"default" { return false }
    lx.next();
    if lx.tok != T::RBracket { return false }
    lx.next();
    true
}

/// A declared type with its own parameters as arguments, which is what `Self` means in it.
fn itself(name: &str, scope: &Scope) -> Type {
    let g = &scope.gen_;
    let lives = (0..g.lives.len() as u8).map(|i| FIRST + i).collect();
    Type::Of(Box::new(Of { name: name.into(), lives, args: (0..g.types.len() as u8).map(Type::Param).collect() }))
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
/// Pass over doc comments and attributes, of which the place of `#[default]` goes into `mark`. Is there another field or
/// variant after them? None after an error.
fn documented(lx: &mut Lexer, diags: &mut Vec<Diag>, what: &str, close: T, mark: &mut Option<(u32, u32)>) -> Option<bool> {
    let mut old = false;
    let mut last = None;
    while matches!(lx.tok, T::OuterDoc | T::Hash) {
        let from = lx.start;
        if lx.tok == T::OuterDoc { lx.next() } else if let mut rest = lx.clone() && default_mark(&mut rest) {
            if mark.is_some() || what != "variant" { diags.push(diag("bad-attribute", from, rest.prev_end, "`#[default]` marks one variant of an enum, once".into())) }
            *lx = rest;
            *mark = Some((from, lx.prev_end));
        } else {
            let mut attrs = Attrs { deprecated: old, ..Attrs::default() };
            if !attribute(lx, diags, &mut attrs) { return None }
            old = attrs.deprecated;
            if !attrs.harmless() { diags.push(diag("unsupported", from, lx.prev_end, format!("this attribute on a {what} is not supported; put `#[allow(..)]` on the type (other attributes have no replacement)"))) }
        }
        last = Some((from, lx.prev_end));
    }
    if lx.tok != close { return Some(true) }
    if let Some((s, e)) = last { diags.push(diag("doc-comment", s, e, format!("there is no {what} after this"))) }
    Some(false)
}

/// The fields in `{ x: i32 }` or `(i32)`, up to just after what closes them. `module`: as in `item_start`, or None in a variant,
/// whose fields cannot say that they are public.
fn fields(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, close: T, at: &mut Vec<FieldAt>, module: Option<Option<&str>>) -> Option<Vec<FieldSig>> {
    lx.next();
    let mut fields: Vec<FieldSig> = Vec::new();
    while documented(lx, diags, "field", close, &mut None)? {
        let (public, mut open) = ((lx.start, lx.end), 0);
        if lx.tok == T::Pub {
            lx.next();
            open = restricted(lx, diags, module.flatten()).up();
            if module.is_none() { diags.push(diag_fix("syntax", public.0, public.1, "everything in an enum is as public as the enum itself, so there is no `pub` here".into(), Some(Fix { description: "remove it".into(), start: public.0, end: lx.start, replacement: String::new() }))) }
        }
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
        let ty = ty(lx, diags, true, scope, 0).unwrap_or_default();
        let plain_prim = is_eq_first_type(&ty, lx.src.get(start as usize..lx.prev_end as usize).unwrap_or_default());
        if close == T::RParen { field = (start, lx.prev_end) }
        at.push(FieldAt { name: field, ty: (start, lx.prev_end) });
        fields.push(FieldSig { name: s.into(), ty, open, plain_prim });
        if !separated(lx, diags, before, "fields", close) { return None }
    }
    lx.next();
    Some(fields)
}

/// Does `#[derive(PartialEq)]` in rustc compare a field written with this type before
/// non-primitive fields? Rustc matches unparenthesized `bool`, `char`, fixed-width integers
/// (`i8..i128`, `u8..u128`), `f32`, `f64`, and `&`/`&mut` references to them — not `usize`,
/// `isize`, or parenthesized types like `(i32)`.
fn is_eq_first_type(mut ty: &Type, src: &[u8]) -> bool {
    while let Type::Ref(_, inner) | Type::RefMut(_, inner) = ty { ty = inner }
    if !matches!(ty, Type::Prim(p) if !matches!(p, Prim::Unit | Prim::Usize | Prim::Isize)) { return false }
    if !src.contains(&b'(') { return true }
    let Ok(s) = std::str::from_utf8(src) else { return false };
    let mut lx = Lexer::new(s, false);
    lx.next();
    while lx.tok != T::Eof {
        if lx.tok == T::LParen { return false }
        lx.next();
    }
    true
}

#[derive(Default)]
pub struct ConstAt { pub name: (u32, u32), pub hash: u32, pub ty: (u32, u32), pub expr: (u32, u32) }

/// The name and type of a constant in a trait or `impl`, up to its `=` or `;`.
pub fn const_header(lx: &mut Lexer, diags: &mut Vec<Diag>, h: &mut Header) {
    let before = diags.len();
    if lx.tok != T::Ident { return diags.push(unexpected(lx, "a constant name")) }
    (h.name, h.hash, h.constant) = ((lx.start, lx.end), lx.hash, true);
    check_binding(lx, diags);
    lx.next();
    if lx.tok != T::Colon { return diags.push(diag("missing-type", h.name.0, h.name.1, "a constant needs its type, as in `const N: usize = 3;`".into())) }
    lx.next();
    h.ret_at.0 = lx.start;
    let Some(mut t) = ty(lx, diags, true, &mut h.scope, 0) else { return };
    h.ret_at.1 = lx.prev_end;
    // Nothing could be borrowed for less.
    crate::written::each_life(&mut t, &|_| 0, &mut |l| if *l == ANON { *l = crate::written::STATIC });
    h.ret = t;
    if lx.tok != T::Eq && !(h.may_end && lx.tok == T::Semi) && diags.len() == before { diags.push(unexpected(lx, "`=`")) }
}

/// The value of a constant from after its `=`, to just after its `;`. Gives where it stands.
pub fn const_value(lx: &mut Lexer, diags: &mut Vec<Diag>) -> Option<(u32, u32)> {
    let start = lx.start;
    let mut depth = 0;
    loop {
        match lx.tok {
            T::Semi if depth == 0 => break,
            T::LParen | T::LBracket | T::LBrace => depth += 1,
            T::RParen | T::RBracket | T::RBrace if depth > 0 => depth -= 1,
            T::Fn if lx.src.get(lx.pos..).is_some_and(|s| s.trim_ascii_start().starts_with(b"(")) => {}
            T::Fn if depth > 0 => { diags.push(diag("unsupported", lx.start, lx.end, "a function in the value of a constant is not supported; put it before the constant".into())); return None }
            T::Eof | T::Bad | T::RBrace | T::Fn => { diags.push(unexpected(lx, "`;`")); return None }
            _ => {}
        }
        lx.next();
    }
    let at = (start, lx.prev_end);
    if at.1 <= at.0 { diags.push(unexpected(lx, "a value")); return None }
    lx.next();
    Some(at)
}

/// The rest of a constant after `const`, or of a `static`, which ends just after its `;`.
pub fn const_decl(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, at: &mut ConstAt, place: bool) -> Option<ConstSig> {
    if place && lx.tok == T::Mut { diags.push(diag("unsupported", lx.start, lx.end, "`static mut` is not supported; hand a `&mut` to the functions that change it".into())); return None }
    let before = diags.len();
    // `const _: () = assert!(..);` is there for its value alone.
    let nameless = lx.tok == T::Underscore && scope.owner.is_none() && !place;
    if lx.tok != T::Ident && !nameless { diags.push(unexpected(lx, "a constant name")); return None }
    (at.name, at.hash) = ((lx.start, lx.end), if nameless { 0 } else { lx.hash });
    if !nameless { check_binding(lx, diags) }
    lx.next();
    if lx.tok == T::Eq {
        diags.push(diag("missing-type", at.name.0, at.name.1, "a constant needs its type, as in `const N: usize = 3;`".into()));
        return None;
    }
    if lx.tok != T::Colon { diags.push(unexpected(lx, "`:` and a type")); return None }
    lx.next();
    at.ty.0 = lx.start;
    let ty = ty(lx, diags, true, scope, 0);
    at.ty.1 = lx.prev_end;
    if lx.tok != T::Eq { if diags.len() == before { diags.push(unexpected(lx, "`=`")) } return None }
    lx.next();
    at.expr = const_value(lx, diags)?;
    let ty = ty?;
    let expr = marks::bare(&lx.src[at.expr.0 as usize..at.expr.1 as usize]);
    let known = match ty { Type::Prim(p) => simple_const(p as Tv, expr), _ => None };
    // `Scanner::put` makes a line and column of it.
    let begins = if expr.contains(&b'|') { (at.name.0, at.expr.0) } else { (0, 0) };
    Some(ConstSig { ty, value: known.map_or_else(|| ConstValue::Text(shown(expr).into()), ConstValue::Bits), place, at: begins })
}

/// The rest of `type Name<T> = ..;` after `type`, which ends just after its `;`.
pub fn alias(lx: &mut Lexer, diags: &mut Vec<Diag>, scope: &mut Scope, name: &mut (u32, u32), at: &mut (u32, u32)) -> Option<AliasSig> {
    if lx.tok != T::Ident { diags.push(unexpected(lx, "the name of the type")); return None }
    *name = (lx.start, lx.end);
    if prim(text(lx)).is_some() || matches!(text(lx), b"str" | b"String" | b"std" | b"core") {
        diags.push(diag("reserved-name", lx.start, lx.end, format!("`{}` is the name of a built-in type", shown(text(lx)))));
    }
    lx.next();
    if lx.tok == T::Lt && !generics(lx, diags, scope) { return None }
    if lx.tok != T::Eq { diags.push(unexpected(lx, "`=` and a type")); return None }
    lx.next();
    at.0 = lx.start;
    let ty = ty(lx, diags, true, scope, 0)?;
    at.1 = lx.prev_end;
    if lx.tok != T::Semi { diags.push(unexpected(lx, "`;`")); return None }
    lx.next();
    let gen_ = std::mem::take(&mut scope.gen_);
    Some(AliasSig { generics: (!gen_.is_empty()).then(|| Arc::new(gen_)), ty })
}

/// The value of an expression that is only a literal that fits its type, which
/// most constants and lengths are.
pub fn simple_const(ty: Tv, s: &[u8]) -> Option<u64> {
    let (neg, digits) = match s { [b'-', rest @ ..] => (true, rest), _ => (false, s) };
    if ty == BOOL { return match s { b"true" => Some(1), b"false" => Some(0), _ => None } }
    if !digits.first()?.is_ascii_digit() { return None }
    if ty == Prim::F64 as Tv {
        if !digits.iter().all(|c| c.is_ascii_digit() || *c == b'.') || !digits.contains(&b'.') { return None }
        let (bits, _) = lex::parse_float(digits).ok()?;
        return Some(if neg { bits ^ 1 << 63 } else { bits });
    }
    if ty == Prim::F32 as Tv {
        if !digits.iter().all(|c| c.is_ascii_digit() || *c == b'.') || !digits.contains(&b'.') { return None }
        let bits = lex::parse_f32(digits).ok()? as u64;
        return Some(if neg { bits ^ 1 << 31 } else { bits });
    }
    if !is_int_ty(ty) || crate::types::is_128_ty(ty) { return None }
    let (v, suffix) = lex::parse_int(digits).ok()?;
    let (max, signed) = limit(ty);
    if !suffix.is_empty() || neg && !signed || v > (max as u128) + neg as u128 { return None }
    let v = v as u64;
    Some(crate::types::mask(ty, if neg { v.wrapping_neg() } else { v }))
}
