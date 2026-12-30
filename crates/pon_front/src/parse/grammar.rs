//! Items, types and paths, read only to know that they are ones and where they end. What a macro gets as `$x:item`, `$x:ty`
//! or `$x:path` must be one even if the macro throws it away, and what names mean does not matter for that. This is the
//! grammar of rustc before it looks at names; what is not known here is an error. Expressions, patterns and blocks in it are
//! read as always. Nothing here runs for a program without macros.
use super::*;
use super::strip::Place;
use crate::marks::{self, Group};

/// What the items are in.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Owner { Nobody, Own, ForTrait, Trait, Foreign }

impl<'a> Parser<'a> {
    fn eat(&mut self, t: T) -> bool { let is = self.lx.tok == t; if is { self.lx.next() } is }
    fn is(&self, word: &str) -> bool { text(&self.lx) == word.as_bytes() }
    fn a_name(&mut self) { self.expect(T::Ident, "a name") }
    fn ahead_of(&self) -> Lexer<'a> { let mut lx = self.lx.clone(); lx.next(); lx }
    /// `f` for each one between commas, after the opening bracket.
    fn list_to(&mut self, close: T, f: &mut dyn FnMut(&mut Self)) {
        while self.lx.tok != close && !self.fatal {
            f(self);
            if !self.eat(T::Comma) && self.lx.tok != close { self.unexpected("`,` or the end of the list"); }
        }
        self.expect(close, "the end of the list");
    }
    /// The same in `<..>`, from the `<`.
    fn list_in_angles(&mut self, f: &mut dyn FnMut(&mut Self)) {
        if !self.lx.at_angle() { self.unexpected("`<`"); return }
        self.lx.next();
        while !self.fatal && !self.lx.close_angle() {
            f(self);
            if self.eat(T::Comma) { continue }
            if !self.lx.close_angle() { self.unexpected("`,` or `>`"); }
            return;
        }
    }
    /// One level deeper, if that is not too deep.
    fn deeper(&mut self, f: impl FnOnce(&mut Self) -> u32) -> u32 {
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { self.too_deep(self.lx.start); return 0 }
        let n = f(self);
        self.nest -= 1;
        n
    }
    /// Pass over a fragment or what a call becomes.
    fn whole_group(&mut self) {
        let mut depth = 0;
        loop {
            match self.lx.tok { T::Open => depth += 1, T::Close => depth -= 1, T::Eof | T::Bad => { self.unexpected("the end of what a macro got"); return } _ => {} }
            self.lx.next();
            if depth == 0 { return }
        }
    }

    // -------------------------------------------- Types

    /// A type, and of how many names it is a path, or 0. `plus`: may bounds be joined in it, as in `impl A + B`?
    pub(super) fn a_type(&mut self, plus: bool) -> u32 { self.deeper(|p| p.type_here(plus)) }
    fn type_here(&mut self, plus: bool) -> u32 {
        match self.lx.tok {
            T::Ident | T::Up | T::SelfValue | T::SelfType | T::PathSep => {
                let n = self.a_path();
                // What a macro gives is a type.
                if self.strips() && self.eat(T::Not) { crate::item::skip_group(&mut self.lx); return 2 }
                return n;
            }
            T::Not | T::Underscore => self.lx.next(),
            T::LParen => { self.lx.next(); self.list_to(T::RParen, &mut |p| { p.a_type(true); }) }
            T::Star => {
                self.lx.next();
                if !matches!(self.lx.tok, T::Const | T::Mut) { self.unexpected("`const` or `mut`"); return 0 }
                self.lx.next();
                self.a_type(false);
            }
            T::LBracket => {
                self.lx.next();
                self.a_type(true);
                if self.eat(T::Semi) { self.a_value() }
                self.expect(T::RBracket, "`]`");
            }
            T::And | T::AndAnd => {
                self.lx.next();
                self.eat(T::Lifetime);
                self.eat(T::Mut);
                self.a_type(false);
            }
            _ if matches!(self.lx.tok, T::For | T::Fn) || self.is("unsafe") || self.is("extern") => {
                if self.lx.tok == T::For { self.for_lives() }
                if self.is("unsafe") { self.lx.next() }
                self.external();
                self.expect(T::Fn, "`fn`");
                self.expect(T::LParen, "`(`");
                self.list_to(T::RParen, &mut |p| {
                    let g = p.attributes();
                    if matches!(p.lx.tok, T::Ident | T::Underscore) && p.ahead_of().tok == T::Colon { p.lx.next(); p.lx.next() }
                    p.a_type(true);
                    p.settle(g, Place::Param);
                });
                if self.eat(T::Arrow) { self.a_type(false); }
            }
            T::Lt | T::Shl => {
                self.lx.at_angle();
                self.lx.next();
                self.a_type(true);
                if self.eat(T::As) { self.a_path(); }
                if !self.lx.close_angle() { self.unexpected("`>`"); }
                self.expect(T::PathSep, "`::`");
                self.names();
            }
            T::Open => {
                let (kind, first) = (marks::group(text(&self.lx)), self.ahead_of().tok);
                if !matches!(kind, Group::Type | Group::Path | Group::Call | Group::Calls | Group::Braces) { self.unexpected("a type"); return 0 }
                self.whole_group();
                return matches!(first, T::Ident | T::Up | T::SelfValue | T::SelfType | T::PathSep | T::Open) as u32 * 2;
            }
            _ if self.lx.tok == T::Impl || self.is("dyn") => {
                self.lx.next();
                let n = self.bounds();
                if n == 0 || n > 1 && !plus { self.unexpected("one trait"); }
            }
            _ => { self.unexpected("a type"); }
        }
        0
    }
    /// A path as it stands in a type, and how many names it has.
    pub(super) fn a_path(&mut self) -> u32 {
        if self.lx.tok == T::Open && marks::group(text(&self.lx)) == Group::Path { self.whole_group(); return 2 }
        self.eat(T::PathSep);
        self.names()
    }
    fn names(&mut self) -> u32 {
        let mut n = 0;
        while !self.fatal {
            if !matches!(self.lx.tok, T::Ident | T::Up | T::SelfValue | T::SelfType) { self.unexpected("a name"); break }
            self.lx.next();
            n += 1;
            if self.lx.tok == T::PathSep && matches!(self.ahead_of().tok, T::Lt | T::Shl | T::LParen) { self.lx.next() }
            match self.lx.tok {
                T::Lt | T::Shl => self.arguments(),
                T::LParen => {
                    self.lx.next();
                    self.list_to(T::RParen, &mut |p| { p.a_type(true); });
                    if self.eat(T::Arrow) { self.a_type(false); }
                }
                _ => {}
            }
            if !self.eat(T::PathSep) { break }
        }
        n
    }
    pub(super) fn arguments(&mut self) {
        self.list_in_angles(&mut |p| {
            if p.eat(T::Lifetime) || p.is_number() { return }
            let named = p.lx.tok == T::Ident;
            let n = p.a_type(true);
            if !(named && n == 1) { return }
            if p.eat(T::Colon) { p.bounds(); } else if p.eat(T::Eq) {
                let start = p.lx.start;
                // rustc has it, but not in what is stable.
                if p.is_number() { p.stop(diag("unsupported", start, p.lx.prev_end, "a constant of a trait with a value is not supported here".into())); } else { p.a_type(true); }
            }
        });
    }
    /// Pass over a value that can be an argument without braces, or one in them.
    fn is_number(&mut self) -> bool {
        match self.lx.tok {
            T::Int | T::Float | T::Str | T::Char | T::True | T::False => self.lx.next(),
            T::Minus => { self.lx.next(); if matches!(self.lx.tok, T::Int | T::Float) { self.lx.next() } else { self.unexpected("a number"); } }
            T::LBrace => { self.block(false); }
            T::Open if matches!(marks::group(text(&self.lx)), Group::Expr | Group::Literal | Group::Block) => self.whole_group(),
            _ => return false,
        }
        true
    }
    /// `A + ?B + 'a`, perhaps none, and how many there are; one more if a `+` ends it.
    fn bounds(&mut self) -> u32 {
        let mut n = 0;
        while !self.fatal {
            match self.lx.tok {
                T::Lifetime => self.lx.next(),
                T::LParen => { self.lx.next(); self.a_bound(); self.expect(T::RParen, "`)`") }
                T::Question | T::For | T::Ident | T::Up | T::SelfValue | T::SelfType | T::PathSep | T::Open => self.a_bound(),
                _ => return n + (n > 0) as u32,
            }
            n += 1;
            if !self.eat(T::Plus) { break }
        }
        n
    }
    fn a_bound(&mut self) {
        if !self.eat(T::Question) && self.lx.tok == T::For { self.for_lives() }
        self.a_path();
    }
    /// `for<'a, 'b>`
    fn for_lives(&mut self) { self.lx.next(); self.list_in_angles(&mut |p| p.expect(T::Lifetime, "a lifetime")) }
    fn lives(&mut self) { while self.eat(T::Lifetime) && self.eat(T::Plus) {} }
    /// `<'a, T: A, const N: usize>`, if there is one.
    fn parameters(&mut self) {
        if !self.lx.at_angle() { return }
        self.list_in_angles(&mut |p| {
            let g = p.attributes();
            if p.eat(T::Lifetime) { if p.eat(T::Colon) { p.lives() } return p.settle(g, Place::Generic) }
            if p.eat(T::Const) {
                p.a_name();
                p.expect(T::Colon, "`:`");
                p.a_type(true);
                if p.eat(T::Eq) && !p.is_number() { p.unexpected("a number, or a value in braces"); }
                return p.settle(g, Place::Generic);
            }
            p.a_name();
            if p.eat(T::Colon) { p.bounds(); }
            if p.eat(T::Eq) { p.a_type(true); }
            p.settle(g, Place::Generic);
        });
    }
    /// `where T: A, 'a: 'b`, if there is one.
    fn conditions(&mut self) -> bool {
        if !self.is("where") { return false }
        self.lx.next();
        while !matches!(self.lx.tok, T::LBrace | T::Semi | T::Eq) && !self.fatal {
            if self.eat(T::Lifetime) { self.expect(T::Colon, "`:`"); self.lives() } else {
                if self.lx.tok == T::For { self.for_lives() }
                self.a_type(false);
                self.expect(T::Colon, "`:`");
                self.bounds();
            }
            if !self.eat(T::Comma) { break }
        }
        true
    }

    // -------------------------------------------- Items

    fn a_value(&mut self) {
        if let Some(s) = &mut self.made.strip { s.constant += 1 }
        let e = self.expr(0);
        self.only_conditions(e, false);
        if let Some(s) = &mut self.made.strip { s.constant -= 1 }
    }
    /// `#[..]` and comments for documentation.
    fn attributes(&mut self) -> u32 {
        if self.strips() { return self.given() }
        while !self.fatal {
            if self.eat(T::OuterDoc) { continue }
            if !self.eat(T::Hash) { break }
            self.expect(T::LBracket, "`[`");
            self.a_name();
            while self.eat(T::PathSep) { self.a_name() }
            if self.eat(T::Eq) { self.a_value() } else if matches!(self.lx.tok, T::LParen | T::LBracket | T::LBrace) { crate::item::skip_group(&mut self.lx) }
            self.expect(T::RBracket, "`]`");
        }
        0
    }
    /// `pub`, `pub(crate)` and the like. A type in parentheses can follow it too.
    fn visibility(&mut self) -> bool {
        if !self.eat(T::Pub) { return false }
        if self.lx.tok != T::LParen { return true }
        let mut lx = self.ahead_of();
        if lx.tok == T::In {
            (self.lx.next(), self.lx.next());
            self.eat(T::PathSep);
            loop {
                if !matches!(self.lx.tok, T::Ident | T::Up | T::SelfValue) { self.unexpected("a name"); }
                self.lx.next();
                if self.fatal || !self.eat(T::PathSep) { break }
            }
            self.expect(T::RParen, "`)`");
        } else if matches!(lx.tok, T::Up | T::SelfValue) && { lx.next(); lx.tok == T::RParen } { for _ in 0..3 { self.lx.next() } }
        true
    }
    /// An item with its attributes.
    pub(super) fn an_item(&mut self) { self.an_item_of(Owner::Nobody) }
    pub(super) fn an_item_of(&mut self, owner: Owner) {
        let g = self.attributes();
        let mut place = Place::Fn;
        self.deeper(|p| { place = p.item_here(owner); 0 });
        self.settle(g, place);
    }
    /// Read an item in a block, if one begins here.
    #[cold]
    pub(super) fn item_in_block(&mut self) -> bool {
        let mut p = Parser::new("", None);
        p.lx = self.lx.clone();
        p.attributes();
        let mut next = p.lx.clone();
        next.next();
        let item = match p.lx.tok {
            T::Fn | T::Struct | T::Impl | T::Pub => true,
            T::Const => matches!(next.tok, T::Ident | T::Underscore | T::Fn | T::ItemKw) || matches!(text(&next), b"async" | b"unsafe"),
            T::OtherKw => matches!(text(&p.lx), b"async" | b"unsafe") && (matches!(next.tok, T::Fn | T::Impl) || matches!(text(&next), b"unsafe" | b"extern" | b"trait")),
            T::Ident => p.begins_rules() && self.strips(),
            T::ItemKw => matches!(next.tok, T::Fn | T::Str | T::Ident | T::Mut | T::Up | T::SelfValue | T::PathSep | T::LBrace | T::Star),
            _ => false,
        };
        if item { self.an_item() }
        item
    }
    /// The items up to the `}` of a module, `impl` or trait, from its `{`.
    fn items(&mut self, owner: Owner) {
        self.expect(T::LBrace, "`{`");
        if self.strips() { self.inner_attributes(if owner == Owner::Nobody { Place::InMod } else { Place::InOwner }) }
        while self.eat(T::InnerDoc) {}
        while !self.fatal && !self.eat(T::RBrace) {
            let g = self.attributes();
            let place = self.item_here(owner);
            self.settle(g, place);
        }
    }
    fn item_here(&mut self, owner: Owner) -> Place {
        let owned = owner != Owner::Nobody;
        if self.lx.tok == T::Open {
            let kind = marks::group(text(&self.lx));
            if !matches!(kind, Group::Calls | Group::Braces) { self.unexpected("an item"); return Place::Call }
            if self.strips() {
                self.lx.next();
                while !self.fatal && !matches!(self.lx.tok, T::Close | T::Eof) { self.an_item_of(owner) }
                self.lx.next();
            } else { self.whole_group() }
            if kind == Group::Calls { self.expect(T::Semi, "`;`") }
            return Place::Call;
        }
        let public = self.visibility();
        if self.strips() && matches!(self.lx.tok, T::Ident | T::Up | T::SelfValue | T::PathSep) && !(self.lx.tok == T::Ident && self.is("union")) { return self.macro_item() }
        let (mut word, mut tok) = (text(&self.lx), self.lx.tok);
        self.lx.next();
        let is_unsafe = word == b"unsafe" && !owned && (self.lx.tok == T::Impl || self.is("trait"));
        if is_unsafe { (word, tok) = (text(&self.lx), self.lx.tok); self.lx.next() }
        match (tok, word) {
            (T::Fn, _) => self.function(),
            (T::ItemKw, b"extern") if !owned && (self.lx.tok == T::LBrace || self.lx.tok == T::Str && self.ahead_of().tok == T::LBrace) => { self.of_abi(); self.items(Owner::Foreign); return Place::Foreign }
            (T::ItemKw, b"extern") if !owned && self.is("crate") => {
                self.lx.next();
                if !self.eat(T::SelfValue) { self.a_name() }
                if self.eat(T::As) && !self.eat(T::Underscore) { self.a_name() }
                self.expect(T::Semi, "`;`");
            }
            (T::Const, _) if self.lx.tok == T::Fn || self.is("async") || self.is("unsafe") || self.is("extern") => self.function_after(tok, word),
            (T::OtherKw, b"unsafe") if !owned && self.is("extern") && { let mut lx = self.ahead_of(); if lx.tok == T::Str { lx.next() } lx.tok == T::LBrace } => return self.item_here(owner),
            (T::OtherKw, b"async" | b"unsafe") | (T::ItemKw, b"extern") => self.function_after(tok, word),
            (T::Const, _) => { self.made.function = false; if !self.eat(T::Underscore) { self.a_name() } self.constant() }
            (T::ItemKw, b"type") => {
                self.a_name();
                self.parameters();
                if self.eat(T::Colon) { self.bounds(); }
                self.conditions();
                if self.eat(T::Eq) { self.a_type(true); self.conditions(); }
                self.expect(T::Semi, "`;`");
            }
            _ if owned && !(owner == Owner::Foreign && word == b"static") => { self.no_item(tok, word, "a function, constant or type") }
            (T::ItemKw, b"static") => { self.eat(T::Mut); self.a_name(); self.constant() }
            (T::Struct, _) => {
                self.a_name();
                self.parameters();
                let limited = self.conditions();
                match self.lx.tok {
                    T::LBrace => self.fields(),
                    T::LParen if !limited => { self.fields(); self.conditions(); self.expect(T::Semi, "`;`") }
                    _ => self.expect(T::Semi, "`;`"),
                }
            }
            (T::ItemKw, b"enum") => {
                self.a_name();
                self.parameters();
                self.conditions();
                self.expect(T::LBrace, "`{`");
                self.list_to(T::RBrace, &mut |p| {
                    let g = p.attributes();
                    p.a_name();
                    if matches!(p.lx.tok, T::LBrace | T::LParen) { p.fields() }
                    if p.eat(T::Eq) { p.a_value() }
                    p.settle(g, Place::Variant);
                });
            }
            (T::ItemKw, b"trait") => {
                self.a_name();
                self.parameters();
                if self.eat(T::Colon) { self.bounds(); }
                self.conditions();
                self.items(Owner::Trait);
            }
            (T::Impl, _) if !public => {
                self.parameters();
                let path = self.a_type(true) > 0;
                let of_trait = self.lx.tok == T::For;
                if of_trait { if path { self.lx.next(); self.a_type(true); } else { self.unexpected("`{`, since this is no trait"); } } else if is_unsafe { self.unexpected("`for`"); }
                self.conditions();
                self.items(if of_trait { Owner::ForTrait } else { Owner::Own });
                if of_trait { return Place::ImplFor }
            }
            (T::ItemKw, b"mod") => { self.a_name(); if !self.eat(T::Semi) { self.items(Owner::Nobody) } }
            (T::ItemKw, b"use") => { self.used(); self.expect(T::Semi, "`;`") }
            _ => self.no_item(tok, word, "an item"),
        }
        let is_fn = tok == T::Fn || tok == T::OtherKw || word == b"extern" || tok == T::Const && self.made.function;
        match owner {
            Owner::Own if is_fn => Place::Method,
            Owner::ForTrait if is_fn => Place::ImplMethod,
            Owner::Trait if is_fn => Place::TraitMethod,
            Owner::Own | Owner::ForTrait | Owner::Trait if tok == T::Const => Place::OwnedConst,
            Owner::Own | Owner::ForTrait | Owner::Trait | Owner::Foreign => Place::Owned,
            Owner::Nobody => match word {
                b"struct" => Place::Struct, b"enum" => Place::Enum, b"static" => Place::Static, b"trait" => Place::Trait, b"impl" => Place::Impl, b"mod" => Place::Mod,
                b"use" => Place::Use, b"type" => Place::Type, b"const" if !is_fn => Place::Const,
                _ => Place::Fn,
            },
        }
    }
    fn no_item(&mut self, tok: T, word: &[u8], wanted: &str) {
        let known = matches!(tok, T::ItemKw | T::OtherKw | T::Impl | T::Struct);
        let m = if known { format!("`{}` is not supported here in what a macro gets", String::from_utf8_lossy(word)) } else { format!("expected {wanted}") };
        let d = diag(if known { "unsupported" } else { "syntax" }, self.lx.prev_end, self.lx.prev_end, m);
        self.stop(d);
    }
    /// `const async unsafe extern "C" fn ..`, of which the first word was read.
    fn function_after(&mut self, tok: T, word: &[u8]) {
        let mut at = match word { b"const" => 0, b"async" => 1, b"unsafe" => 2, _ => 3 };
        if at == 3 { self.of_abi() }
        while !self.fatal && !self.eat(T::Fn) {
            let next = match text(&self.lx) { b"async" => 1, b"unsafe" => 2, b"extern" => 3, _ => return self.no_item(tok, word, "a function") };
            if next <= at { self.unexpected("`fn`"); return }
            at = next;
            if at == 3 { self.external() } else { self.lx.next() }
        }
        self.function()
    }
    /// `extern "C"`, if it is there.
    fn external(&mut self) { if self.is("extern") { self.lx.next(); self.of_abi() } }
    fn of_abi(&mut self) { if matches!(text(&self.lx).first(), Some(b'"' | b'r')) { self.eat(T::Str); } }
    /// `(..) -> T` and a body or `;`, from the name.
    fn function(&mut self) {
        self.made.function = true;
        self.a_name();
        self.parameters();
        self.expect(T::LParen, "`(`");
        let mut first = true;
        self.list_to(T::RParen, &mut |p| {
            let g = p.attributes();
            if !(std::mem::take(&mut first) && p.receiver()) {
                p.pattern(false);
                p.expect(T::Colon, "`:`");
                p.a_type(true);
            }
            p.settle(g, Place::Param);
        });
        if self.eat(T::Arrow) { self.a_type(true); }
        self.conditions();
        if self.eat(T::Semi) { return }
        if let Some(s) = &mut self.made.strip { s.inside += 1 }
        self.made.body = self.lx.start;
        self.block(false);
        if let Some(s) = &mut self.made.strip { s.inside -= 1 }
    }
    /// `self`, `&'a mut self` or `mut self: T`.
    fn receiver(&mut self) -> bool {
        let mut lx = self.lx.clone();
        let by_ref = lx.tok == T::And;
        if by_ref { lx.next(); if lx.tok == T::Lifetime { lx.next() } }
        if lx.tok == T::Mut { lx.next() }
        if lx.tok != T::SelfValue { return false }
        lx.next();
        if lx.tok == T::PathSep { return false }
        self.lx = lx;
        if !by_ref && self.eat(T::Colon) { self.a_type(true); }
        true
    }
    /// The type and value of a constant, from its `:`.
    fn constant(&mut self) {
        self.expect(T::Colon, "`:`");
        self.a_type(true);
        if self.eat(T::Eq) { self.a_value() }
        self.expect(T::Semi, "`;`");
    }
    /// `{ a: A, b: B }` or `(A, B)`
    fn fields(&mut self) {
        let named = self.lx.tok == T::LBrace;
        self.lx.next();
        self.list_to(if named { T::RBrace } else { T::RParen }, &mut |p| {
            let g = p.attributes();
            p.visibility();
            if named { p.a_name(); p.expect(T::Colon, "`:`") }
            p.a_type(true);
            p.settle(g, Place::Field);
        });
    }
    /// What follows after `use`: `a::{b as c, d::*}`.
    fn used(&mut self) {
        self.deeper(|p| {
            p.eat(T::PathSep);
            loop {
                match p.lx.tok {
                    T::Star => { p.lx.next(); return 0 }
                    T::LBrace => { p.lx.next(); p.list_to(T::RBrace, &mut |p| p.used()); return 0 }
                    T::Ident | T::Up | T::SelfValue => p.lx.next(),
                    _ => { p.unexpected("a name"); return 0 }
                }
                if !p.eat(T::PathSep) { break }
            }
            if p.eat(T::As) && !p.eat(T::Underscore) { p.a_name() }
            0
        });
    }
}
