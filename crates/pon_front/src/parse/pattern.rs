//! Patterns, and what they stand in: `match`, `let` with more than a name, and loops
//! and parameters that take their value apart.
use super::*;

/// What a pattern is, and what its fields hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    /// Something already reported.
    Err,
    /// `_`
    Wild,
    /// `..` in a tuple, variant or list.
    Rest,
    /// A name: `extra[a..a+4]` is its start, end and hash, and the pattern after `@` or NONE.
    /// `flags` say how it is bound. The checker sets `b` to the declaration.
    Bind,
    /// A constant: the node `a`.
    Value,
    /// From `a` to `b`, nodes or NONE; without the end unless `CLOSED` is in `flags`.
    Range,
    /// `&a`, or with `MUTABLE` `&mut a`.
    Ref,
    /// Any of `extra[a..a+b]`.
    Or,
    /// `(..)` of `extra[a..a+b]`.
    Tuple,
    /// `[..]` of `extra[a..a+b]`, for an array or a slice.
    List,
    /// `Name(..)` of `extra[a..a+b]`, before which a `Name` stands. The checker sets `c` to the
    /// number of the variant.
    Variant,
    /// `Name { .. }`: `b` times start, end and hash of a field and a pattern, from `extra[a]` on,
    /// before which a `Name` stands. `OPEN` in `flags` if there is a `..`. The checker sets `c`
    /// as for Variant, if it is one, and replaces each hash by the field's number.
    Struct,
    /// The variant or constant whose `Name` stands before `extra[a]`. The checker makes it a
    /// Variant or Value.
    Path,
}
#[derive(Clone, Copy, Debug)]
pub struct Pat { pub start: u32, pub end: u32, pub a: u32, pub b: u32, pub c: u32, pub kind: P, pub flags: u8 }
/// Flags of patterns.
pub const MUTABLE: u8 = 1;
pub const BY_REFERENCE: u8 = 2;
pub const CLOSED: u8 = 4;
pub const OPEN: u8 = 8;
/// The checker's: this name is bound as a `&` or `&mut` though it does not say so.
pub const IMPLICIT: u8 = 16;
/// It is no pattern of the program: `c` is the variant from the beginning.
pub const BUILT: u8 = 32;
/// This list is a byte string, so it is for a reference.
pub const BYTES: u8 = 4;
/// The types in `::<..>` after its name stand in `extra` behind its parts.
pub const TYPES: u8 = 128;
/// This name stands before `@ ..` in a list.
pub const SPREAD: u8 = 64;

/// Set on a Bind by the checker: its variables refer to the value, which is no place, so that
/// lasts as long as they do.
pub const HELD: u8 = 16;
/// Set on a Bind that takes a parameter apart: its variables come right after that and before the next one.
pub const APART: u8 = 32;

/// Hashes of variables without a name, which stand for a whole pattern. No name is written at
/// the place that they are named after.
pub const HIDDEN: u32 = 0;
/// `op` of a node with an error that an assignment may take back.
const BLANK: u8 = 1;

impl<'a> Parser<'a> {
    pub(super) fn pat_node(&mut self, kind: P, start: u32, [a, b]: [u32; 2], flags: u8) -> u32 {
        self.pats.push(Pat { start, end: self.lx.prev_end, a, b, c: NONE, kind, flags });
        self.pats.len() as u32 - 1
    }
    fn bad_pattern(&mut self, msg: &str) -> u32 {
        self.stop_unsupported(msg);
        self.pat_node(P::Err, self.lx.start, [0; 2], 0)
    }

    /// `p`, or with `any` also `p | q`.
    pub fn pattern(&mut self, any: bool) -> u32 {
        let start = self.lx.start;
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { self.too_deep(start); return self.pat_node(P::Err, start, [0; 2], 0) }
        if any && self.lx.tok == T::Or { self.lx.next() }
        let first = if self.lx.tok == T::Open { self.group_pattern(any) } else { self.one_pattern() };
        let mut p = first;
        if self.lx.tok == T::Or && any {
            let base = self.tmp.len();
            self.tmp.push(first);
            while self.lx.tok == T::Or && !self.fatal { self.lx.next(); let q = self.one_pattern(); self.tmp.push(q) }
            let list = self.moved(base);
            p = self.pat_node(P::Or, start, list, 0);
        }
        if self.lx.tok == T::OrOr { self.unexpected("`|`"); }
        self.nest -= 1;
        p
    }
    /// Move what is on `tmp` from `base` on to `extra`: where it is, and how much.
    fn moved(&mut self, base: usize) -> [u32; 2] {
        let a = self.extra.len() as u32;
        let n = (self.tmp.len() - base) as u32;
        self.extra.extend(self.tmp.drain(base..));
        [a, n]
    }

    fn one_pattern(&mut self) -> u32 {
        let start = self.lx.start;
        match self.lx.tok {
            T::Underscore => { self.lx.next(); self.pat_node(P::Wild, start, [0; 2], 0) }
            T::And | T::AndAnd => {
                let twice = self.lx.tok == T::AndAnd;
                self.lx.next();
                let mutable = self.lx.tok == T::Mut;
                if mutable { self.lx.next() }
                self.nest += 1;
                if self.nest > MAX_NEST && self.no_room() { self.too_deep(start); return self.pat_node(P::Err, start, [0; 2], 0) }
                let bare = self.lx.tok != T::LParen;
                let p = self.one_pattern();
                self.nest -= 1;
                let of = self.pats[p as usize];
                if bare && of.kind == P::Range {
                    let fix = Fix { description: "put the range in parentheses".into(), start: of.start, end: of.end, replacement: format!("({})", String::from_utf8_lossy(&self.piece(of.start, of.end))) };
                    self.soft("syntax", of.start, of.end, "a range after `&` needs parentheses".into(), Some(fix));
                }
                let p = self.pat_node(P::Ref, start, [p, 0], mutable as u8 * MUTABLE);
                if twice { self.pat_node(P::Ref, start, [p, 0], 0) } else { p }
            }
            T::LParen => {
                self.lx.next();
                let base = self.tmp.len();
                let commas = self.patterns(T::RParen);
                if !commas && self.tmp.len() == base + 1 && self.pats[self.tmp[base] as usize].kind != P::Rest {
                    return self.tmp.pop().unwrap_or(0);
                }
                let list = self.moved(base);
                self.pat_node(P::Tuple, start, list, 0)
            }
            T::LBracket => {
                self.lx.next();
                let base = self.tmp.len();
                self.patterns(T::RBracket);
                for i in base..self.tmp.len() {
                    let q = self.tmp[i] as usize;
                    if self.pats[q].kind == P::Bind && let sub = self.extra[self.pats[q].a as usize + 3] && sub != NONE && self.pats[sub as usize].kind == P::Rest { self.pats[q].flags |= SPREAD }
                }
                let list = self.moved(base);
                self.pat_node(P::List, start, list, 0)
            }
            T::Mut => { self.lx.next(); self.binding(start, MUTABLE) }
            T::OtherKw if text(&self.lx) == b"ref" => {
                self.lx.next();
                let mutable = self.lx.tok == T::Mut;
                if mutable { self.lx.next() }
                self.binding(start, BY_REFERENCE | mutable as u8 * MUTABLE)
            }
            T::Ident | T::SelfType | T::Up | T::SelfValue | T::Lt | T::Shl => self.named_pattern(false),
            T::PathSep => {
                self.rooted();
                if self.lx.tok != T::Ident { self.unexpected("a pattern"); return self.pat_node(P::Err, start, [0; 2], 0) }
                if self.made.checking && !self.lx.ahead().starts_with(b"::") { self.lx.next(); return self.pat_node(P::Wild, start, [0; 2], 0) }
                self.named_pattern(false)
            }
            T::Str if self.lx.src[start as usize] == b'b' => {
                let end = self.lx.end;
                let bytes = self.byte_string(start, end);
                self.lx.next();
                let base = self.tmp.len();
                for b in bytes {
                    let v = self.mk(K::Lit, crate::Prim::U8 as u8, start, end, [b as u32, 0, 0], Up { flags: 0, depth: 0 });
                    let p = self.pat_node(P::Value, start, [v, 0], 0);
                    self.tmp.push(p);
                }
                let list = self.moved(base);
                self.pat_node(P::List, start, list, BYTES)
            }
            T::Int | T::Float | T::Str | T::Char | T::True | T::False | T::Minus => { let v = self.limit(); self.ranged(start, v) }
            T::DotDot => {
                let next = self.lx.ahead().first().copied().unwrap_or(b')');
                if text(&self.lx) == b".." && matches!(next, b')' | b',' | b'}' | b']' | b'|' | b'=') {
                    self.lx.next();
                    return self.pat_node(P::Rest, start, [0; 2], 0);
                }
                self.ranged(start, NONE)
            }
            T::Const => self.bad_pattern("`const` blocks are not supported"),
            T::Open => self.group_pattern(true),
            _ => { self.unexpected("a pattern"); self.pat_node(P::Err, start, [0; 2], 0) }
        }
    }

    /// Patterns up to and including `close`, on `tmp`. Was there a comma?
    fn patterns(&mut self, close: T) -> bool {
        let mut commas = false;
        while self.lx.tok != close && !self.fatal {
            let p = self.pattern(true);
            self.tmp.push(p);
            if self.lx.tok == T::Comma { self.lx.next(); commas = true } else if self.lx.tok != close { self.unexpected(if close == T::RBracket { "`,` or `]`" } else { "`,` or `)`" }); }
        }
        self.lx.next();
        commas
    }

    /// The name that a pattern binds, after `mut` or `ref`.
    fn binding(&mut self, start: u32, flags: u8) -> u32 {
        if self.lx.tok != T::Ident { self.unexpected("a variable name"); return self.pat_node(P::Err, start, [0; 2], 0) }
        check_binding(&self.lx, &mut self.diags);
        let name = [self.lx.start, self.lx.end, self.lx.hash];
        self.lx.next();
        self.bound(start, name, flags)
    }
    fn bound(&mut self, start: u32, name: [u32; 3], flags: u8) -> u32 {
        let mut sub = NONE;
        if self.lx.tok == T::At { self.lx.next(); sub = self.one_pattern() }
        let a = self.extra.len() as u32;
        self.extra.extend(name);
        self.extra.push(sub);
        self.pat_node(P::Bind, start, [a, NONE], flags)
    }

    /// A number, character, text or constant in a pattern.
    pub(super) fn limit(&mut self) -> u32 {
        match self.lx.tok {
            T::Int | T::Float | T::Str | T::Char | T::True | T::False => self.primary(),
            T::Minus => {
                let start = self.lx.start;
                self.lx.next();
                if !matches!(self.lx.tok, T::Int | T::Float) && !self.begins_literal() { return self.unexpected("a number") }
                let e = self.primary();
                if !matches!(self.nodes[e as usize].kind, K::Lit | K::Float) { return self.unexpected("a number") }
                if self.nodes[e as usize].kind == K::Lit { self.nodes[e as usize].flags |= NEGLIT }
                let up = self.up(0, &[e]);
                self.mk(K::Neg, 0, start, self.lx.prev_end, [e, 0, 0], up)
            }
            T::PathSep => { self.rooted(); if self.lx.tok == T::Ident { self.limit() } else { self.unexpected("a constant") } }
            T::Ident | T::SelfType | T::Lt | T::Shl => match (self.lx.start, self.path()) {
                (start, Some((name, typed))) if name[1] != 0 || typed[1] > 0 => self.long_limit(start, name, typed),
                (_, Some(([.., s, e, hash], _))) => self.mk(K::Path, 0, s, e, [s, e, hash], Up { flags: 0, depth: 0 }),
                (_, None) => self.err(self.lx.start, self.lx.end),
            },
            T::Open => self.group_limit(),
            _ => self.unexpected("a constant"),
        }
    }
    /// A path as a constant.
    fn long_limit(&mut self, start: u32, name: [u32; NAME], typed: [u32; 2]) -> u32 {
        let a = self.extra.len() as u32;
        self.extra.extend(name);
        self.extra.extend(typed);
        self.mk(K::Long, if typed[1] > 0 { TYPED } else { 0 }, start, self.lx.prev_end, [a, 0, 0], Up { flags: 0, depth: 0 })
    }
    /// What starts with a constant, or with the `..` before one: a range or that constant.
    pub(super) fn ranged(&mut self, start: u32, from: u32) -> u32 {
        if self.lx.tok != T::DotDot { return self.pat_node(P::Value, start, [from, 0], 0) }
        let closed = match text(&self.lx) { b".." => 0, b"..=" => CLOSED, _ => { self.unexpected("`..` or `..=`"); 0 } };
        self.lx.next();
        let open = !matches!(self.lx.tok, T::Int | T::Float | T::Str | T::Char | T::True | T::False | T::Minus | T::Ident | T::SelfType | T::Lt | T::Shl | T::PathSep | T::Open);
        if open && (closed != 0 || from == NONE) { self.unexpected("the end of the range"); }
        let to = if open { NONE } else { self.limit() };
        self.pat_node(P::Range, start, [from, to], closed)
    }

    /// Pass over the `::` that a path begins with. Where only the grammar counts, any name can come after it.
    fn rooted(&mut self) {
        let mut next = self.lx.clone();
        next.next();
        if self.made.checking && next.tok == T::Ident { self.lx = next } else { crate::written::from_root(&mut self.lx) }
    }
    /// `Name`, `Type::Name` or `<Type as Trait>::Name`: as in `extra`, and where the types after it are. None after an error.
    fn path(&mut self) -> Option<([u32; NAME], [u32; 2])> {
        if matches!(self.lx.tok, T::Lt | T::Shl) {
            let (name, typed) = self.qualified_name(self.lx.start)?;
            if typed[1] > 0 || matches!(self.lx.tok, T::LParen | T::LBrace) { self.stop_unsupported("only a constant can stand in a pattern after a path that begins with `<`"); return None }
            return Some((name, typed));
        }
        let (first, start, end, hash) = (self.lx.tok, self.lx.start, self.lx.end, self.lx.hash);
        self.lx.next();
        if self.lx.tok == T::PathSep { self.path_after(first, start, end, hash) } else { Some(([0, 0, start, end, hash], [0; 2])) }
    }

    /// `whole`: it is a path from a macro.
    pub(super) fn named_pattern(&mut self, whole: bool) -> u32 {
        let start = self.lx.start;
        let before = self.lx.tok;
        if matches!(before, T::Up | T::SelfValue) && !self.lx.ahead().starts_with(b"::") {
            self.unexpected("a pattern");
            return self.pat_node(P::Err, start, [0; 2], 0);
        }
        let Some((name, typed)) = self.path() else { return self.pat_node(P::Err, start, [0; 2], 0) };
        // What a macro gives is a pattern.
        if self.lx.tok == T::Not && self.strips() {
            self.skip_given();
            return self.pat_node(P::Wild, start, [0; 2], 0);
        }
        let long = name[1] != 0;
        if whole {
            if self.lx.tok != T::Close { self.unexpected("the end of the path that the macro got"); return self.pat_node(P::Err, start, [0; 2], 0) }
            self.lx.next();
        }
        let types = if typed[1] > 0 { TYPES } else { 0 };
        let special = !long && matches!(self.src(name[2], name[3]), b"None" | b"Some" | b"Ok" | b"Err");
        match self.lx.tok {
            T::LParen => {
                self.lx.next();
                let base = self.tmp.len();
                self.patterns(T::RParen);
                self.extra.extend(name);
                let list = self.moved(base);
                if types != 0 { self.extra.extend(typed) }
                self.pat_node(P::Variant, start, list, types)
            }
            T::LBrace => self.struct_pattern(start, name, typed),
            T::DotDot if long || self.src(name[2], name[2] + 1)[0].is_ascii_uppercase() => {
                let v = if long || types != 0 { self.long_limit(start, name, typed) } else { self.mk(K::Path, 0, start, self.lx.prev_end, [name[2], name[3], name[4]], Up { flags: 0, depth: 0 }) };
                self.ranged(start, v)
            }
            // A name with `::<>` is no variable.
            _ if long || special || whole || self.lx.prev_end != name[3] || before == T::SelfType => {
                self.extra.extend(name);
                let a = self.extra.len() as u32;
                if types != 0 { self.extra.extend(typed) }
                self.pat_node(P::Path, start, [a, 0], types)
            }
            _ => self.bound(start, [name[2], name[3], name[4]], 0),
        }
    }
    /// `Name { x, y: p, .. }` from its `{`.
    fn struct_pattern(&mut self, start: u32, name: [u32; NAME], typed: [u32; 2]) -> u32 {
        self.lx.next();
        let base = self.tmp.len();
        let mut flags = 0;
        while self.lx.tok != T::RBrace && !self.fatal {
            let given = self.given_here();
            let from = self.lx.start;
            if self.lx.tok == T::DotDot && given == 0 {
                self.lx.next();
                flags = OPEN;
                if self.lx.tok != T::RBrace { self.unexpected("`}`"); }
                break;
            }
            let mut how = 0;
            if self.lx.tok == T::OtherKw && text(&self.lx) == b"ref" { how |= BY_REFERENCE; self.lx.next() }
            if self.lx.tok == T::Mut { how |= MUTABLE; self.lx.next() }
            let number = how == 0 && self.lx.tok == T::Int;
            if self.lx.tok != T::Ident && !number { self.unexpected("a field name"); break }
            let field = [self.lx.start, self.lx.end, self.lx.hash];
            if how == 0 && !number && self.lx.ahead().first() != Some(&b':') { check_binding(&self.lx, &mut self.diags) }
            self.lx.next();
            if number && self.lx.tok != T::Colon { self.unexpected("`:`"); break }
            let p = if how == 0 && self.lx.tok == T::Colon { self.lx.next(); self.pattern(true) } else {
                let a = self.extra.len() as u32;
                self.extra.extend(field);
                self.extra.push(NONE);
                self.pat_node(P::Bind, from, [a, NONE], how)
            };
            self.tmp.extend(field);
            self.tmp.push(p);
            if given != 0 { self.settle(given, Place::PatternField) }
            if self.lx.tok == T::Comma { self.lx.next() } else if self.lx.tok != T::RBrace { self.unexpected("`,` or `}`"); }
        }
        self.lx.next();
        self.extra.extend(name);
        let [a, n] = self.moved(base);
        if typed[1] > 0 { flags |= TYPES; self.extra.extend(typed) }
        self.pat_node(P::Struct, start, [a, n / 4], flags)
    }

    // -------------------------------------------- Where patterns stand

    /// Is it `..`, or `name @ ..` in a list?
    pub fn is_rest(&self, p: u32) -> bool { let p = self.pats[p as usize]; p.kind == P::Rest || p.flags & SPREAD != 0 }
    /// Is it only a name or `_`, which a plain `let` binds?
    fn is_name(&self, p: u32) -> bool {
        let p = self.pats[p as usize];
        p.kind == P::Wild || p.kind == P::Bind && p.flags & BY_REFERENCE == 0 && self.extra[p.a as usize + 3] == NONE
    }

    /// `match x { p if c => e, .. }` from the `match`.
    pub(super) fn match_expr(&mut self) -> u32 {
        let start = self.lx.start;
        self.nest += 1;
        if self.nest > MAX_NEST && self.no_room() { return self.too_deep(start) }
        self.lx.next();
        let of = self.cond();
        if self.lx.tok != T::LBrace { return self.unexpected("`{`") }
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        let base = self.tmp.len();
        let mut up = self.up(CF, &[of]);
        while self.lx.tok != T::RBrace && !self.fatal {
            let given = if self.strips() { self.given() } else { 0 };
            if self.lx.tok == T::Hash { self.stop_unsupported("this attribute is not supported here; leave it out (`#[cfg(..)]` and those that only change warnings, such as `#[allow(..)]`, are supported)"); }
            while self.lx.tok == T::OuterDoc { self.lx.next() }
            let p = self.pattern(true);
            let mut guard = NONE;
            if self.lx.tok == T::If {
                self.lx.next();
                guard = self.guard();
                self.join(&mut up, guard);
            }
            self.expect(T::FatArrow, "`=>`");
            let mut blocky = matches!(self.lx.tok, T::LBrace | T::If | T::While | T::For | T::Loop | T::Match | T::Lifetime | T::Open) || self.is_unsafe_block();
            // As at the start of a statement, `{ .. } - 1` does not go on after the `}`.
            let body = if blocky {
                let e = self.primary();
                blocky = self.has_ended(e) && !matches!(self.lx.tok, T::Dot | T::Question);
                if !blocky { let e = self.postfix(e); self.climb(e, 0) } else { e }
            } else { self.expr(0) };
            self.whole_value(body);
            self.join(&mut up, body);
            self.tmp.extend([p, guard, body]);
            match self.lx.tok {
                T::Comma => self.lx.next(),
                T::RBrace => {}
                _ if blocky => {}
                _ => { self.unexpected("`,` or `}`"); }
            }
            if given != 0 { self.settle(given, Place::Arm) }
        }
        self.lx.next();
        self.nest -= 1;
        self.in_cond = cond;
        let [a, n] = self.moved(base);
        self.mk(K::Match, 0, start, self.lx.prev_end, [of, a, n / 3], up)
    }
    /// The condition after the `if` of an arm.
    fn guard(&mut self) -> u32 {
        let lets = std::mem::replace(&mut self.lets, 0);
        let e = self.expr(0);
        self.only_conditions(e, true);
        self.lets = lets;
        e
    }

    /// `matches!(x, p if c)` from the token before the `(`, as a Match that gives a bool.
    pub(super) fn matches(&mut self, start: u32) -> u32 {
        let cond = std::mem::replace(&mut self.in_cond, false);
        self.lx.next();
        let of = self.expr(0);
        self.expect(T::Comma, "`,` and a pattern");
        // Rust's macros do not know that a pattern can begin so.
        let from = self.lx.start;
        let half = self.raw(from, self.lx.end) == b"..=";
        let p = self.pattern(true);
        if half { self.soft("syntax", from, self.lx.prev_end, "in `matches!`, a pattern that begins with `..=` needs parentheses".into(), None) }
        let mut up = self.up(CF, &[of]);
        let mut guard = NONE;
        if self.lx.tok == T::If { self.lx.next(); guard = self.guard(); self.join(&mut up, guard) }
        self.ends();
        if self.lx.tok == T::Comma { self.lx.next(); self.ends() }
        self.expect(T::RParen, "`)`");
        self.in_cond = cond;
        let end = self.lx.prev_end;
        let leaf = Up { flags: 0, depth: 0 };
        let yes = self.mk(K::Bool, 0, start, end, [1, 0, 0], leaf);
        let rest = self.pat_node(P::Wild, start, [0; 2], 0);
        let no = self.mk(K::Bool, 0, start, end, [0; 3], leaf);
        let a = self.extra.len() as u32;
        self.extra.extend([p, guard, yes, rest, NONE, no]);
        self.mk(K::Match, 0, start, end, [of, a, 2], up)
    }

    /// `let p = x` in a condition, from the `let`.
    pub(super) fn let_condition(&mut self) -> u32 {
        let start = self.lx.start;
        self.lx.next();
        let p = self.pattern(true);
        self.expect(T::Eq, "`=`");
        // `&&` and `||` do not belong to the value.
        let e = self.expr(5);
        self.lets += 1;
        let up = self.up(CF, &[e]);
        self.mk(K::Is, 0, start, self.lx.prev_end, [p, e, 0], up)
    }
    /// `let` may only be one of the conditions that `&&` joins. With `allowed` unset, not even that.
    pub(crate) fn only_conditions(&mut self, mut e: u32, allowed: bool) {
        let count = std::mem::replace(&mut self.lets, 0);
        if count == 0 || self.fatal { return }
        let mut found = 0;
        if allowed {
            loop {
                let n = self.nodes[e as usize];
                let is = |id: u32| (self.nodes[id as usize].kind == K::Is && self.nodes[id as usize].flags & PAREN == 0) as u32;
                if n.kind != K::And || n.flags & PAREN != 0 { found += is(e); break }
                found += is(n.b);
                e = n.a;
            }
        }
        if found == count { return }
        let bad = self.nodes.iter().rposition(|n| n.kind == K::Is).unwrap_or(0);
        let n = self.nodes[bad];
        self.soft("misplaced-let", n.start, n.end, "`let` in a condition can only be joined with `&&`, and only in `if`, `while` and the condition of an arm; use `matches!` for a bool".into(), None);
    }

    /// `let` from its pattern to the `;`. `flags`: what to do if it was only a name.
    pub(super) fn let_pattern(&mut self, start: u32) -> u32 {
        let p = self.pattern(false);
        if self.lx.tok == T::Or { return self.unexpected("`=`; put a choice in parentheses") }
        let mut ann = NO_TY;
        let mut ty = 0;
        if self.lx.tok == T::Colon {
            self.lx.next();
            ann = self.ty(true);
            if ann == BIG_TY { ty = self.types.len() as u32 - 1 }
        }
        let mut up = Up { flags: 0, depth: 0 };
        let (mut init, mut other) = (NONE, NONE);
        if self.lx.tok == T::Eq {
            self.lx.next();
            init = self.expr(0);
            self.join(&mut up, init);
            if self.lx.tok == T::Else { other = self.let_else(init, &mut up) }
        }
        let end = self.lx.prev_end;
        self.semi();
        let name = self.pats[p as usize];
        if self.is_name(p) && other == NONE && (init != NONE || name.kind != P::Wild) {
            // An ordinary variable.
            let [s, e, hash] = if name.kind == P::Wild { [name.start, name.end, 0] } else { std::array::from_fn(|i| self.extra[name.a as usize + i]) };
            up.flags |= if name.kind == P::Wild { WILD } else if name.flags & MUTABLE != 0 { MUT } else { 0 };
            let a = self.extra.len() as u32;
            self.extra.extend([s, e, hash, ty]);
            return self.mk(K::Let, ann, start, end, [a, init, NONE], up);
        }
        if init == NONE {
            let of = if ann == BIG_TY { Some(self.types[ty as usize].clone()) } else { None };
            let mut names = vec![];
            if other == NONE && matches!(ann, NO_TY | BIG_TY) && self.only_names(p, of.as_ref().map(|t| &t.0), &mut names) && !names.is_empty() {
                let lets: Vec<u32> = names.into_iter().map(|(p, t)| self.let_name(p, t.zip(of.as_ref()).map(|(t, of)| (t.clone(), of.1)))).collect();
                let (last, first) = lets.split_last().unwrap();
                // All but the last are statements of the block that is being read.
                if !self.made.checking && !self.made.matching { self.tmp.extend(first) }
                return *last;
            }
            self.soft("unsupported", start, end, "a pattern needs its value here, as in `let (a, b) = f();`".into(), None);
            return self.err(start, end);
        }
        let a = self.extra.len() as u32;
        self.extra.extend([p, ty]);
        self.mk(K::Bind, ann, start, end, [a, init, other], up)
    }

    /// Is it a tuple of nothing but different names, for a type `of` that says as much of each if there is one? They need no value yet.
    #[cold]
    fn only_names<'t>(&self, p: u32, of: Option<&'t Type>, names: &mut Vec<(u32, Option<&'t Type>)>) -> bool {
        let pat = self.pats[p as usize];
        match (pat.kind, of) {
            (P::Bind, _) => {
                let hash = |p: u32| self.extra[self.pats[p as usize].a as usize + 2];
                let new = self.is_name(p) && !names.iter().any(|n| hash(n.0) == hash(p));
                names.push((p, of));
                new
            }
            (P::Tuple, None) => (0..pat.b).all(|i| self.only_names(self.extra[(pat.a + i) as usize], None, names)),
            (P::Tuple, Some(Type::Tuple(parts))) => parts.len() == pat.b as usize && parts.iter().zip(pat.a..).all(|(t, i)| self.only_names(self.extra[i as usize], Some(t), names)),
            _ => false,
        }
    }
    /// `let` for one of them.
    #[cold]
    fn let_name(&mut self, p: u32, of: Option<(Type, (u32, u32))>) -> u32 {
        let pat = self.pats[p as usize];
        let ann = match of { None => NO_TY, Some((Type::Prim(t), _)) => t as u8, Some(t) => { self.types.push(t); BIG_TY } };
        let [s, e, hash] = std::array::from_fn(|i| self.extra[pat.a as usize + i]);
        let a = self.extra.len() as u32;
        self.extra.extend([s, e, hash, if ann == BIG_TY { self.types.len() as u32 - 1 } else { 0 }]);
        self.mk(K::Let, ann, pat.start, pat.end, [a, NONE, NONE], Up { flags: if pat.flags & MUTABLE != 0 { MUT } else { 0 }, depth: 0 })
    }

    /// What stands after the value `init` of `let .. else { .. }`.
    fn let_else(&mut self, init: u32, up: &mut Up) -> u32 {
        let whole = self.ends_whole();
        self.lx.next();
        let n = self.nodes[init as usize];
        if n.flags & PAREN == 0 && (matches!(n.kind, K::And | K::Or) || !whole && self.piece(n.start, n.end).ends_with(b"}")) {
            self.soft("syntax", n.start, n.end, "before `else`, this value needs parentheses".into(), None);
        }
        let other = self.block(false);
        up.flags |= CF;
        self.join(up, other);
        other
    }
    /// The same for the variable in `extra[name..]`, which needs no `else`. Rust allows one.
    #[cold]
    pub(super) fn needless_else(&mut self, start: u32, (name, ann, init): (usize, u8, u32), mut up: Up) -> u32 {
        let mutable = if std::mem::take(&mut up.flags) & MUT != 0 { MUTABLE } else { 0 };
        self.join(&mut up, init);
        let other = self.let_else(init, &mut up);
        let end = self.lx.prev_end;
        self.semi();
        let [s, e, hash, ty] = std::array::from_fn(|i| self.extra[name + i]);
        let a = self.extra.len() as u32;
        self.extra.extend([s, e, hash, NONE]);
        let p = self.pat_node(P::Bind, s, [a, NONE], mutable);
        self.pats[p as usize].end = e;
        self.extra.extend([p, ty]);
        self.mk(K::Bind, ann, start, end, [a + 4, init, other], up)
    }

    /// `_`, or `..` without a value in a struct: only fine in what an assignment takes apart, which takes back what is said here.
    #[cold]
    pub(super) fn blank(&mut self, code: &'static str, start: u32, end: u32, m: String) -> u32 {
        self.soft(code, start, end, m, None);
        let id = self.err(start, end);
        self.nodes[id as usize].op = BLANK;
        id
    }
    /// Does that stand left of a `=` for a pattern?
    pub(super) fn is_taken_apart(&self, id: u32) -> bool {
        let n = self.nodes[id as usize];
        match n.kind {
            K::Tuple | K::Array | K::Struct => true,
            K::Call => self.has_parts(id),
            K::Err => n.op == BLANK,
            _ => false,
        }
    }
    /// `(a, b) = v`, `[a, b] = v` or `S { a, .. } = v`, as a block that first gives the parts to variables without a name.
    pub(super) fn assign_parts(&mut self, tuple: u32, v: u32) -> u32 {
        let (mut list, mut count) = (vec![], HIDDEN);
        let (start, end) = (self.nodes[tuple as usize].start, self.nodes[v as usize].end);
        // It comes before the assignments that read its variables, as everything does that others need.
        let a = self.extra.len() as u32;
        self.extra.extend([NONE, 0]);
        let up = self.up(0, &[v]);
        let bind = self.mk(K::Bind, NO_TY, start, end, [a, v, NONE], up);
        self.extra[a as usize] = self.assigned(tuple, &mut list, &mut count);
        // A block that ends with the last of them, whose value is `()`.
        let last = list.pop().unwrap_or(NONE);
        list.insert(0, bind);
        let mut up = if last == NONE { Up { flags: 0, depth: 0 } } else { self.up(ASG, &[last]) };
        for &s in &list { self.join(&mut up, s) }
        let a = self.extra.len() as u32;
        self.extra.extend(&list);
        self.mk(K::Block, 0, start, end, [a, list.len() as u32, last], up)
    }
    /// The pattern for what stands left of the `=`, and the assignments that follow.
    fn assigned(&mut self, id: u32, list: &mut Vec<u32>, count: &mut u32) -> u32 {
        let n = self.nodes[id as usize];
        let (start, end) = (n.start, n.end);
        let pat = |a, b, kind| Pat { start, end, a, b, c: NONE, kind, flags: 0 };
        let name = |p: &Self, at: u32| -> [u32; NAME] { std::array::from_fn(|i| p.extra[at as usize + i]) };
        let p = match n.kind {
            K::Tuple | K::Array => {
                let parts: Vec<u32> = (n.a..n.a + n.b).map(|i| self.assigned(self.extra[i as usize], list, count)).collect();
                self.extra.extend(&parts);
                pat(self.extra.len() as u32 - n.b, n.b, if n.kind == K::Tuple { P::Tuple } else { P::List })
            }
            K::Path | K::Field | K::Index | K::Part | K::Deref => {
                *count += 1;
                let name = [start, end, *count];
                let v = self.mk(K::Path, 0, start, end, name, Up { flags: 0, depth: 0 });
                let up = self.up(ASG, &[id, v]);
                let set = self.mk(K::Assign, 0, start, end, [id, v, 0], up);
                self.nodes[set as usize].flags |= SEMI;
                list.push(set);
                self.extra.extend(name);
                self.extra.push(NONE);
                pat(self.extra.len() as u32 - 4, NONE, P::Bind)
            }
            K::Err if n.op == BLANK => { self.take_back(n); pat(0, 0, P::Wild) }
            K::Range if n.a == NONE && n.b == NONE && n.flags & PAREN == 0 => pat(0, 0, P::Rest),
            K::Call if n.op != TYPED && self.has_parts(id) => {
                let name = name(self, n.b - NAME as u32);
                let parts: Vec<u32> = (n.b..n.b + n.c).map(|i| self.assigned(self.extra[i as usize], list, count)).collect();
                self.extra.extend(name);
                self.extra.extend(&parts);
                pat(self.extra.len() as u32 - n.c, n.c, P::Variant)
            }
            K::Struct if n.c == NONE => {
                let (name, mut fields) = (name(self, n.a), vec![]);
                let first = n.a as usize + NAME;
                for i in (first..).step_by(4).take(n.b as usize) {
                    fields.extend_from_slice(&self.extra[i..i + 3]);
                    let p = self.assigned(self.extra[i + 3], list, count);
                    fields.push(p);
                }
                let mut open = 0;
                if n.op & REST != 0 {
                    let rest = self.nodes[self.extra[first + n.b as usize * 4] as usize];
                    if rest.kind == K::Err && rest.op == BLANK { self.take_back(rest) } else { self.soft("syntax", rest.start, rest.end, "no value can stand here behind `..`".into(), None) }
                    open = OPEN;
                }
                self.extra.extend(name);
                self.extra.extend(&fields);
                Pat { flags: open, ..pat(self.extra.len() as u32 - n.b * 4, n.b, P::Struct) }
            }
            _ => {
                self.soft("unsupported", start, end, "here only variables, fields and elements can be assigned to".into(), None);
                pat(0, 0, P::Err)
            }
        };
        self.pats.push(p);
        self.pats.len() as u32 - 1
    }

    /// What was said of a `_` or `..` when it was read.
    fn take_back(&mut self, n: Node) {
        if let Some(i) = self.diags.iter().rposition(|d| (d.start, d.end) == (n.start, n.end) && matches!(d.code, "unsupported" | "syntax")) { self.diags.remove(i); }
    }

    /// `let p = v;` where `v` is the variable that is named after the text at `at`.
    pub(crate) fn unpack(&mut self, p: u32, at: [u32; 3]) -> u32 {
        let (s, e) = { let p = self.pats[p as usize]; (p.start, p.end) };
        let v = self.mk(K::Path, 0, at[0], at[1], at, Up { flags: 0, depth: 0 });
        let a = self.extra.len() as u32;
        self.extra.extend([p, 0]);
        let up = self.up(0, &[v]);
        self.mk(K::Bind, NO_TY, s, e, [a, v, NONE], up)
    }
    /// Put statements before a block, as a block around it.
    pub(crate) fn before(&mut self, list: &[u32], body: u32) -> u32 {
        if list.is_empty() || self.fatal { return body }
        let mut up = self.up(0, &[body]);
        for &s in list { self.join(&mut up, s); self.nodes[s as usize].flags |= APART }
        let a = self.extra.len() as u32;
        self.extra.extend(list);
        let n = self.nodes[body as usize];
        self.mk(K::Block, 0, n.start, n.end, [a, list.len() as u32, body], up)
    }

    /// The variables of a loop: the words of a For from the first on, but for the end of
    /// the range, its flags, and statements that take more complicated patterns apart.
    pub(super) fn loop_pattern(&mut self, p: u32, head: u32) -> ([u32; 3], [u32; 4], u8, Vec<u32>) {
        let pat = self.pats[p as usize];
        // What counts along gives two values.
        let mut pair = false;
        let mut n = self.nodes[head as usize];
        while n.kind == K::Method {
            let name = self.src(self.extra[n.b as usize - 3], self.extra[n.b as usize - 2]);
            pair = matches!(name, b"enumerate" | b"char_indices");
            // Other methods may give other items.
            if pair || !matches!(name, b"rev" | b"step_by" | b"skip" | b"take" | b"filter" | b"skip_while" | b"take_while" | b"inspect" | b"chain" | b"fuse") { break }
            n = self.nodes[n.a as usize];
        }
        let mut list = vec![];
        let mut first = [NONE, 0, 0, 0];
        let mut second = p;
        if pair {
            match pat.kind {
                P::Tuple if pat.b == 2 && (0..2).all(|i| self.pats[self.extra[(pat.a + i) as usize] as usize].kind != P::Rest) => {
                    let one = self.extra[pat.a as usize];
                    second = self.extra[pat.a as usize + 1];
                    let (name, f, _) = self.loop_variable(one, false, &mut list);
                    first = [name[0], name[1], name[2], if f & WILD != 0 { FIRST_WILD } else { 0 } | if f & MUT != 0 { FIRST_MUT } else { 0 }];
                }
                P::Wild => first = [pat.start, pat.end, 0, FIRST_WILD],
                _ => {
                    // The whole pair.
                    let names = [[pat.start, pat.end, HIDDEN], [pat.start, pat.end, HIDDEN + 1]];
                    let ends = names.map(|n| self.mk(K::Path, 0, pat.start, pat.end, n, Up { flags: 0, depth: 0 }));
                    let a = self.extra.len() as u32;
                    self.extra.extend(ends);
                    let both = self.mk(K::Tuple, 0, pat.start, pat.end, [a, 2, 0], Up { flags: 0, depth: 1 });
                    let a = self.extra.len() as u32;
                    self.extra.extend([p, 0]);
                    let up = self.up(0, &[both]);
                    list.push(self.mk(K::Bind, NO_TY, pat.start, pat.end, [a, both, NONE], up));
                    return (names[1], [names[0][0], names[0][1], names[0][2], 0], 0, list);
                }
            }
        }
        let (var, flags, copy) = self.loop_variable(second, true, &mut list);
        if copy { first[3] |= BY_COPY }
        (var, first, flags, list)
    }
    /// One variable of a loop: its name and flags, and whether a `&` before it copies.
    pub(super) fn loop_variable(&mut self, p: u32, last: bool, list: &mut Vec<u32>) -> ([u32; 3], u8, bool) {
        let mut pat = self.pats[p as usize];
        let copy = last && pat.kind == P::Ref && pat.flags & MUTABLE == 0 && self.is_name(pat.a) && self.pats[pat.a as usize].kind == P::Bind;
        if copy { pat = self.pats[pat.a as usize] } else if !self.is_name(p) {
            let name = [pat.start, pat.end, HIDDEN];
            list.push(self.unpack(p, name));
            return (name, 0, false);
        }
        if pat.kind == P::Wild { return ([pat.start, pat.end, 0], WILD, false) }
        (std::array::from_fn(|i| self.extra[pat.a as usize + i]), if pat.flags & MUTABLE != 0 { MUT } else { 0 }, copy)
    }
}
