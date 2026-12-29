//! The part of the generator for characters, text and vectors, and for printing.
use super::*;
use std::cell::Cell;

const PIECES: [&str; 26] =
    ["a", "b", "ab", "x", "hello", "World", "foo bar", " ", "  ", ",", "a,b", "1", "42", "-7", "z\n", "\t", "\"", "'", "\\", "{}", "é", "ß", "漢", "🎉", "e\u{301}", "\u{a0}"];

/// Text for a literal: mostly short and plain, now and then with characters of several bytes.
pub fn words(r: &mut Rng) -> String {
    let n = [0, 1, 1, 1, 2, 2, 3, 5][r.below(8)];
    let plain = r.chance(65);
    (0..n).map(|_| PIECES[r.below(if plain { 14 } else { PIECES.len() })]).collect()
}
pub fn character(r: &mut Rng) -> char {
    if r.chance(75) {
        return *r.pick(&['a', 'b', 'x', 'o', ' ', ',', 'Z', '0', '7', 'A', 'z', '9']);
    }
    *r.pick(&['\'', '"', '\\', '\n', '\t', '\r', '\0', '{', '~', '\u{7f}', '\u{80}', 'é', 'ß', 'ÿ', 'Ā', '漢', '\u{301}', '\u{2028}', '\u{d7ff}', '\u{e000}', '🎉', '\u{10ffff}'])
}
/// How many elements a vector starts with.
pub fn length(r: &mut Rng, p: &Prog, e: Ty) -> usize {
    if matches!(e, Ty::S(s) if choose::nested(p, s)) {
        return r.below(3);
    }
    [0, 1, 2, 2, 3, 3, 4, 5, 6][r.below(9)]
}
/// A way to write a vector of these elements.
pub fn how(r: &mut Rng, p: &Prog, e: Ty) -> u8 {
    [0, 0, 0, 1, if p.clone_(e) { 2 } else { 0 }][r.below(5)]
}

fn meth(name: &'static str, v: Vec<Expr>) -> Expr {
    Expr::Meth(name, v)
}
/// What a dot may follow: it finds references and what they refer to by itself.
pub fn bare(e: Expr) -> Expr {
    match e {
        Expr::Ref(_, a) => bare(*a),
        Expr::Deref(a) => *a,
        e => e,
    }
}
fn small(n: usize) -> Expr {
    num(n as u128, Ty::Usize)
}
fn sorts(t: Ty) -> bool {
    t.is_int() || t.textual() || matches!(t, Ty::Bool | Ty::Char)
}

impl Gen<'_> {
    pub(super) fn character(&mut self, d: u32) -> Expr {
        let (d1, t) = (d - 1, Ty::Char);
        match self.r.weighted(&[40, 15, 12, 12, 8, 8, 3]) {
            0 => self.leaf(t),
            1 => Expr::Cast(b(self.expr(Ty::U8, d1)), t),
            2 => meth(*self.r.pick(&["to_ascii_uppercase", "to_ascii_lowercase"]), vec![self.expr(t, d1)]),
            3 => self.call(t, d).unwrap_or_else(|| self.leaf(t)),
            4 => self.if_value(t, d1),
            5 => Expr::Block(self.block(t, d1, 2)),
            _ => self.loop_value(t, d1),
        }
    }
    pub(super) fn static_text(&mut self, d: u32) -> Expr {
        let (d1, t) = (d - 1, Ty::Text);
        match self.r.weighted(&[60, 14, 14, 8, 4]) {
            0 => self.leaf(t),
            1 => self.call(t, d).unwrap_or_else(|| self.leaf(t)),
            2 => self.if_value(t, d1),
            3 => Expr::Block(self.block(t, d1, 2)),
            _ => self.loop_value(t, d1),
        }
    }
    /// Work with borrows that end with the expression it makes.
    pub(super) fn briefly<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let n = self.locks.len();
        let x = f(self);
        self.locks.truncate(n);
        x
    }
    pub(super) fn string(&mut self, d: u32) -> Expr {
        let (d1, t) = (d - 1, Ty::Str);
        match self.r.weighted(&[16, 14, 14, 14, 8, 9, 10, 6, 12, 6, 5, 3, 3]) {
            0 => self.leaf(t),
            1 => self.copy_of(t, d),
            2 => {
                let old = self.barrier;
                let parts = self.parts_to_print(d1);
                self.barrier = old;
                Expr::Format(parts)
            }
            3 => self.briefly(|g| {
                let x = g.expr(Ty::Str, d1);
                bin(Op::Add, x, g.look(true, d1))
            }),
            4 => {
                let fails = self.choose(Use::Read, &|t| matches!(t, Ty::Fail(_)));
                if let Some(s) = fails.filter(|_| self.r.chance(40)) {
                    return meth("to_string", vec![bare(self.place(&s, 1))]);
                }
                let ty = self.scalar();
                meth("to_string", vec![self.expr(ty, d1)])
            }
            5 => self.briefly(|g| {
                let arg = g.r.chance(30);
                let x = g.look(arg, d1);
                match g.r.below(3) {
                    0 => Expr::Make("from", vec![x]),
                    1 => meth("to_string", vec![bare(x)]),
                    // From a `&&str` this makes a `&str`.
                    _ => meth("to_owned", vec![if let Expr::Ref(_, x) = x { *x } else { x }]),
                }
            }),
            6 => self.briefly(|g| {
                let x = bare(g.look(false, d1));
                match g.r.below(4) {
                    0 => meth(*g.r.pick(&["to_ascii_uppercase", "to_ascii_lowercase"]), vec![x]),
                    1 => {
                        let n = if g.r.chance(80) { small(g.r.below(5)) } else { bin(Op::And, g.expr(Ty::Usize, d1), small(7)) };
                        meth("repeat", vec![x, n])
                    }
                    2 => {
                        let from = g.pattern(d1);
                        meth("replace", vec![x, from, g.look(true, d1)])
                    }
                    _ => meth("to_string", vec![meth(*g.r.pick(&["trim", "trim_start", "trim_end"]), vec![x])]),
                }
            }),
            7 => self.briefly(|g| {
                let e = *g.r.pick(&[Ty::Str, Ty::Text]);
                let list = g.slice(e, false, d1);
                if g.r.chance(40) { meth("concat", vec![bare(list)]) } else { meth("join", vec![bare(list), g.look(true, d1.min(1))]) }
            }),
            8 => self.call(t, d).unwrap_or_else(|| self.leaf(t)),
            9 => self.if_value(t, d1),
            10 => Expr::Block(self.block(t, d1, 2)),
            11 => self.loop_value(t, d1),
            _ => self.taken(t),
        }
    }
    pub(super) fn vector(&mut self, ty: Ty, d: u32) -> Expr {
        let Ty::V(e) = ty else { unreachable!() };
        let (d1, e) = (d - 1, *e);
        match self.r.weighted(&[20, 25, 15, 14, 8, 8]) {
            0 => self.leaf(ty),
            1 => self.build(ty, d1),
            2 if self.p.clone_(e) => {
                let x = self.expr(e, d1);
                let n = if self.r.chance(70) { small(self.r.below(7)) } else { bin(Op::Rem, self.expr(Ty::Usize, d1), small(9)) };
                Expr::VecRep(e, b(x), b(n))
            }
            3 if self.p.clone_(e) => self.briefly(|g| {
                let s = g.slice(e, false, d1);
                meth("to_vec", vec![bare(s)])
            }),
            4 => self.taken(ty),
            5 => self.copy_of(ty, d),
            _ => self.build(ty, d1),
        }
    }
    /// `x.clone()` if there is something to clone.
    fn copy_of(&mut self, ty: Ty, d: u32) -> Expr {
        match self.choose(Use::Read, &|t| t == ty) {
            Some(s) if self.p.clone_(ty) => {
                let e = self.place(&s, 1);
                Expr::Clone(b(bare(e)))
            }
            _ => self.build(ty, d - 1),
        }
    }
    /// An element taken out of a vector, mostly after a look at its length.
    fn taken(&mut self, ty: Ty) -> Expr {
        let Some(s) = self.choose(Use::BorrowMut, &|t| matches!(t, Ty::V(e) if *e == ty)).filter(|_| self.refill.is_none()) else { return self.leaf(ty) };
        let e = bare(self.place(&s, 1));
        let name = *self.r.pick(&["remove", "swap_remove"]);
        let len = Expr::Len(b(e.clone()));
        if has_effect(&e) || self.r.chance(15) {
            return meth(name, vec![e, small(0)]);
        }
        let last = s.lens.is_empty() && self.r.chance(50);
        let at = if last { bin(Op::Sub, len.clone(), small(1)) } else { small(0) };
        let other = self.briefly(|g| g.leaf(ty));
        Expr::If(b(bin(Op::Gt, len, small(0))), Block::value(meth(name, vec![e, at])), Some(b(Expr::Block(Block::value(other)))))
    }
    /// What to look for in text.
    pub(super) fn pattern(&mut self, d: u32) -> Expr {
        if self.r.chance(45) { self.expr(Ty::Char, d.min(1)) } else { self.look(true, d.min(1)) }
    }
    /// Part of something that has a length. With `m` it is for writing, and borrowed so before the
    /// ends of the range are worked out.
    pub(super) fn cut(&mut self, of: Expr, m: bool, d: u32) -> Expr {
        let of = bare(of);
        let ask = !has_effect(&of) && !m;
        let len = || Expr::Len(b(of.clone()));
        let (x, y, closed) = match self.r.below(20) {
            0 | 1 => (None, None, false),
            2..5 => (Some(small(self.r.below(3) / 2)), None, false),
            5..7 => (None, Some(small(self.r.below(3) / 2)), false),
            7 => (Some(small(0)), Some(small(self.r.below(2))), true),
            8 => (Some(small(self.r.below(3))), Some(small(1 + self.r.below(5))), false),
            // Often backwards.
            9 if d > 0 => (Some(self.expr(Ty::Usize, 1)), Some(small(self.r.below(5))), false),
            _ if !ask => (None, Some(small(0)), false),
            9..12 => (None, Some(bin(Op::Div, len(), small(2))), false),
            12..14 => (Some(bin(Op::Div, len(), small(2))), None, false),
            14..16 => (Some(len()), None, false),
            16..18 => (Some(small(0)), Some(len()), false),
            _ if d > 0 => (Some(bin(Op::Rem, self.expr(Ty::Usize, 1), bin(Op::Add, len(), small(1)))), None, false),
            _ => (Some(bin(Op::Sub, len(), small(1))), None, false),
        };
        Expr::Sub(b(of), x.map(b), y.map(b), closed)
    }
    /// Borrowed text; the borrow stays. As an argument (`arg`) it may also be `&s` of a String `s`.
    pub(super) fn look(&mut self, arg: bool, d: u32) -> Expr {
        // Names of `&str` parameters and loop variables.
        let names: Vec<usize> = self.visible().into_iter().filter(|&i| self.scope[i].mode == Mode::Str && self.allowed(&(i, vec![]), Use::Read)).collect();
        if !names.is_empty() && self.r.chance(45) {
            let i = *self.r.pick(&names);
            self.hold(&(i, vec![]), false);
            let e = Expr::Var(self.scope[i].v);
            return match self.r.below(6) {
                0 => Expr::Ref(false, b(self.cut(e, false, d))),
                1 => meth(*self.r.pick(&["trim", "trim_start", "trim_end"]), vec![e]),
                _ => e,
            };
        }
        if d > 0 && self.r.chance(12) {
            if let Some(e) = self.call(refer(Ty::Text, Mode::Str), d) {
                return e;
            }
        }
        if self.r.chance(if self.keep { 85 } else { 60 }) {
            if let Some(s) = self.choose(Use::Read, &|t| t.textual()) {
                let e = self.place(&s, 1);
                self.hold(&s.at, false);
                let own = s.ty == Ty::Str;
                return match self.r.below(8) {
                    0..3 => Expr::Ref(false, b(self.cut(e, false, d))),
                    3 => meth(*self.r.pick(&["trim", "trim_start", "trim_end"]), vec![bare(e)]),
                    4 if own => meth("as_str", vec![bare(e)]),
                    _ if !own => e,
                    _ if arg => Expr::Ref(false, b(e)),
                    _ => meth("as_str", vec![bare(e)]),
                };
            }
        }
        if d > 0 && self.budget > 0 && !self.keep && self.r.chance(35) {
            let e = self.temporary(Ty::Str, d - 1);
            return if arg { Expr::Ref(false, b(e)) } else { meth("as_str", vec![e]) };
        }
        // A comparison borrows a place, an argument copies it.
        if arg { self.expr(Ty::Text, d.min(1)) } else { self.temporary(Ty::Text, d.min(1)) }
    }
    /// A borrowed slice with elements of this type; the borrow stays.
    pub(super) fn slice(&mut self, e: Ty, m: bool, d: u32) -> Expr {
        let mode = if m { Mode::SliceMut } else { Mode::Slice };
        self.arg(&Param { v: 0, ty: e, mutable: false, mode, tied: false }, d)
    }
    /// A question about text, characters or vectors.
    pub(super) fn question(&mut self, d: u32) -> Expr {
        self.briefly(|g| match g.r.below(10) {
            0..3 => {
                // Text of different kinds can only be equal or not.
                let (x, y) = (g.r.chance(40), g.r.chance(40));
                let op = if x == y { *g.r.pick(&CMP) } else { *g.r.pick(&CMP[..2]) };
                let mut side = |own: bool| if own { g.shown(Ty::Str, d.min(1)) } else { g.look(false, d.min(1)) };
                bin(op, side(x), side(y))
            }
            3..6 => {
                let c = g.expr(Ty::Char, d.min(1));
                let name = *g.r.pick(&[
                    "is_whitespace", "is_ascii_digit", "is_ascii_alphabetic", "is_ascii_alphanumeric", "is_ascii_uppercase", "is_ascii_lowercase", "is_ascii_punctuation", "is_ascii_whitespace",
                ]);
                meth(name, vec![c])
            }
            6 | 7 => {
                let x = bare(g.look(false, d));
                match g.r.below(4) {
                    0 => meth("is_empty", vec![x]),
                    n => meth(["contains", "starts_with", "ends_with"][n - 1], vec![x, g.pattern(d)]),
                }
            }
            _ => {
                let Some(e) = any_type(g.r, g.p, 100).and_then(|t| t.item()) else { return g.leaf(Ty::Bool) };
                let x = bare(g.slice(e, false, d));
                if !g.p.eq(e) || g.r.chance(30) {
                    return meth("is_empty", vec![x]);
                }
                if g.r.chance(50) {
                    let one = g.shown(e, d.min(1));
                    return meth("contains", vec![x, Expr::Ref(false, b(one))]);
                }
                let name = *g.r.pick(&["starts_with", "ends_with"]);
                meth(name, vec![x, g.slice(e, false, d.min(1))])
            }
        })
    }

    /// A call that changes a String, a vector or the elements of a list.
    pub(super) fn grow(&mut self, d: u32) -> Option<Expr> {
        let p = self.p;
        let slices: Vec<usize> = self.visible().into_iter().filter(|&i| self.scope[i].mode == Mode::SliceMut && self.allowed(&(i, vec![]), Use::BorrowMut)).collect();
        let whole = !slices.is_empty() && self.r.chance(30);
        let s = if whole {
            let i = *self.r.pick(&slices);
            Spot { at: (i, vec![]), lens: vec![], ty: arr(self.scope[i].ty, 1), how: Use::BorrowMut, ends: false }
        } else {
            self.choose(Use::BorrowMut, &|t| t == Ty::Str || t.item().is_some())?
        };
        let place = if whole { Expr::Var(self.scope[s.at.0].v) } else { self.place(&s, 1) };
        let to = bare(place.clone());
        let vector = matches!(s.ty, Ty::V(_)) && self.r.chance(80);
        let inside = s.lens.contains(&Len::Vector);
        // While arguments are worked out the receiver may still be read, but not once one of them has
        // borrowed it. Not so in a vector, where its place is found by a call, and not for a method
        // of slices, where it first turns into a slice, unless it is one.
        let taken = inside || !(whole || vector || s.ty == Ty::Str);
        let simple = !has_effect(&to);
        let ask = Cell::new(!taken && simple);
        let len = Expr::Len(b(to.clone()));
        let n = self.locks.len();
        self.locks.push((s.at.clone(), taken));
        let at = |g: &mut Self, more: usize| match g.r.below(10) {
            0..5 if ask.get() => bin(Op::Rem, g.expr(Ty::Usize, d.min(1)), if more > 0 { bin(Op::Add, len.clone(), small(more)) } else { len.clone() }),
            5..7 if ask.get() && more > 0 => len.clone(),
            5..7 if ask.get() => bin(Op::Sub, len.clone(), small(1)),
            0..5 => bin(Op::Rem, g.expr(Ty::Usize, d.min(1)), small(if let Ty::A(a) = s.ty { a.1 } else { 2 })),
            _ => small(g.r.below(8) / 5),
        };
        let borrow = |g: &mut Self| g.locks.push((s.at.clone(), true));
        let e = if s.ty == Ty::Str {
            match self.r.below(12) {
                0..3 => meth("push", vec![to, self.expr(Ty::Char, d)]),
                3..5 => {
                    borrow(self);
                    meth("push_str", vec![to, self.look(true, d)])
                }
                5..8 => {
                    borrow(self);
                    meth("+=", vec![place, self.look(true, d)])
                }
                8 => meth("insert", vec![to, at(self, 1), self.expr(Ty::Char, d)]),
                9 => {
                    let i = at(self, 1);
                    borrow(self);
                    meth("insert_str", vec![to, i, self.look(true, d)])
                }
                10 => meth("truncate", vec![to, at(self, 1)]),
                _ => meth("clear", vec![to]),
            }
        } else {
            let e = s.ty.item().unwrap();
            let names: &[&str] = if vector {
                &["push", "push", "push", "push", "insert", "insert", "remove", "swap_remove", "truncate", "clear", "resize", "append", "extend_from_slice", "extend_from_slice"]
            } else {
                &["swap", "swap", "reverse", "sort", "sort", "sort_unstable", "fill", "copy_from_slice"]
            };
            let name = *self.r.pick(names);
            // Those that work on slices can have a part.
            let mut to = to;
            if !vector && self.r.chance(30) {
                self.locks.push((s.at.clone(), true));
                ask.set(false);
                to = self.cut(to, true, d);
            }
            match name {
                "push" => meth(name, vec![to, self.expr(e, d)]),
                "insert" => meth(name, vec![to, at(self, 1), self.expr(e, d)]),
                "remove" | "swap_remove" if ask.get() && self.r.chance(60) => {
                    let i = small(self.r.below(3));
                    let safe = bin(Op::Lt, i.clone(), len.clone());
                    Expr::If(b(safe), Block::stmt(meth(name, vec![to, i])), None)
                }
                "remove" | "swap_remove" => meth(name, vec![to, at(self, 0)]),
                "truncate" => meth(name, vec![to, at(self, 1)]),
                "resize" if p.clone_(e) => {
                    let n = if self.r.chance(70) { small(self.r.below(9)) } else { at(self, 3) };
                    meth(name, vec![to, n, self.expr(e, d)])
                }
                "append" => {
                    borrow(self);
                    let from = match self.choose(Use::BorrowMut, &|t| t == s.ty) {
                        Some(o) => self.place(&o, 1),
                        None => self.temporary(s.ty, d),
                    };
                    meth(name, vec![to, Expr::Ref(true, b(from))])
                }
                "extend_from_slice" if p.clone_(e) => {
                    borrow(self);
                    meth(name, vec![to, self.slice(e, false, d)])
                }
                "copy_from_slice" if p.copy(e) => {
                    // The lengths must agree, so mostly make them.
                    let from = match s.lens.is_empty().then_some(s.ty) {
                        Some(Ty::A(a)) if !whole && self.r.chance(70) => Expr::Ref(false, b(self.build(arr(e, a.1), 0))),
                        _ if self.r.chance(80) => {
                            borrow(self);
                            let k = small(self.r.below(2));
                            let to = Expr::Sub(b(whole_of(to)), None, Some(b(k.clone())), false);
                            let x = self.build(arr(e, 1), 0);
                            self.locks.truncate(n);
                            return Some(meth(name, vec![to, Expr::Ref(false, b(Expr::Sub(b(x), None, Some(b(k)), false)))]));
                        }
                        _ => {
                            borrow(self);
                            self.slice(e, false, d)
                        }
                    };
                    meth(name, vec![to, from])
                }
                "fill" if p.clone_(e) => meth(name, vec![to, self.expr(e, d)]),
                "sort" | "sort_unstable" if sorts(e) => meth(name, vec![to]),
                "swap" if simple && s.lens.is_empty() && !whole && !matches!(to, Expr::Sub(..)) && self.r.chance(60) => {
                    // The way people get around the borrow: ask first.
                    let index = |v| Stmt::Let { v, mutable: false, ty: Ty::Usize, typed: false, init: Some(bin(Op::Rem, small(v as usize * 7 % 11), len.clone())) };
                    let swap = meth(name, vec![to, Expr::Var(170), Expr::Var(171)]);
                    Expr::Block(Block { stmts: vec![index(170), index(171), Stmt::Expr(swap, true)], tail: None })
                }
                "swap" => {
                    let i = at(self, 0);
                    let j = at(self, 0);
                    meth(name, vec![to, i, j])
                }
                "clear" => meth(name, vec![to]),
                _ => meth("reverse", vec![to]),
            }
        };
        self.locks.truncate(n);
        Some(e)
    }

    /// A loop over something borrowed, which stays borrowed for the whole loop.
    pub(super) fn over(&mut self, d: u32) -> Option<Expr> {
        let n = self.locks.len();
        let refill = self.refill.take();
        let (x, mut count) = (self.name(), None);
        let pair = |g: &mut Self| loop {
            let v = g.name();
            if v != x {
                return Some(v);
            }
        };
        let (iter, ty, mode) = if self.r.chance(35) {
            let of = bare(self.look(false, d.min(1)));
            let (name, ty, mode) = [
                ("chars", Ty::Char, Mode::Val), ("char_indices", Ty::Char, Mode::Val), ("bytes", Ty::U8, Mode::Val),
                ("split", Ty::Text, Mode::Str), ("split_whitespace", Ty::Text, Mode::Str), ("lines", Ty::Text, Mode::Str),
            ][self.r.weighted(&[4, 3, 2, 3, 2, 1])];
            let mut args = vec![of];
            if name == "split" {
                args.push(self.pattern(1));
            }
            if name == "char_indices" {
                count = pair(self);
            }
            (Iter::Text(name, args, count), ty, mode)
        } else {
            let m = self.r.chance(40);
            // The parameters that are slices themselves.
            let whole: Vec<usize> = self
                .visible()
                .into_iter()
                .filter(|&i| matches!((self.scope[i].mode, m), (Mode::Slice, false) | (Mode::SliceMut, _)) && self.allowed(&(i, vec![]), if m { Use::BorrowMut } else { Use::Read }))
                .collect();
            let how = if m { Use::BorrowMut } else { Use::Read };
            let (e, ty) = if !whole.is_empty() && self.r.chance(50) {
                let i = *self.r.pick(&whole);
                self.hold(&(i, vec![]), m);
                (Expr::Var(self.scope[i].v), self.scope[i].ty)
            } else if let Some(s) = self.choose(how, &|t| t.item().is_some()) {
                let e = self.place(&s, 1);
                self.hold(&s.at, m);
                (e, s.ty.item().unwrap())
            } else {
                self.refill = refill;
                return None;
            };
            let method = self.r.chance(50) || matches!(e, Expr::Var(v) if self.scope.iter().rfind(|l| l.v == v).is_some_and(|l| matches!(l.mode, Mode::Slice | Mode::SliceMut)));
            let e = if self.r.chance(20) {
                self.cut(e, m, d.min(1))
            } else if method {
                bare(e)
            } else {
                e
            };
            if method && !m && self.r.chance(50) {
                count = pair(self);
            }
            (Iter::Refs(m as u8 + method as u8 * 2, b(e), count), ty, if m { Mode::Mut } else { Mode::Ref })
        };
        let loans = self.locks[n..].to_vec();
        let again = self.loops.is_empty();
        let body = self.nested(|g| {
            g.looped(Ty::Unit, true, |g| {
                if let Some(i) = count {
                    g.declare(i, Ty::Usize, false);
                }
                let out = again && g.may_return(&loans);
                g.scope.push(Local { v: x, ty, mutable: false, mode, loans, temp: false, out });
                let mut body = g.block(Ty::Unit, d, 3);
                if g.r.chance(if count.is_some() { 80 } else { 50 }) && (sorts(ty) || ty.is_float()) {
                    // Without this few loops would look at what they are given.
                    let e = if matches!(mode, Mode::Ref | Mode::Mut) && g.r.chance(50) { Expr::Deref(b(Expr::Var(x))) } else { Expr::Var(x) };
                    let mut parts = vec![Part::Arg(e, g.format(ty)), Part::Text(" ".into())];
                    parts.extend(count.map(|i| Part::Name(i, PLAIN)).filter(|p| !matches!(p, Part::Name(i, _) if var_name(*i) == "_0")));
                    body.stmts.insert(0, Stmt::Expr(Expr::Print(To { line: g.r.chance(50), err: false }, parts), true));
                }
                body
            })
        });
        self.locks.truncate(n);
        self.refill = refill;
        Some(Expr::For(x, iter, body))
    }

    /// A way to print a value of this type.
    pub(super) fn format(&mut self, ty: Ty) -> Fmt {
        let r = &mut *self.r;
        let mut f = PLAIN;
        if ty.big() && ty != Ty::Str || ty == Ty::Unit || r.chance(12) {
            f.kind = Conv::Debug;
        }
        if matches!(ty, Ty::Fail(_)) && r.chance(60) {
            return PLAIN;
        }
        if ty.is_float() && r.chance(40) {
            f.digits = Some([0, 1, 2, 3, 6, 9, 17][r.below(7)]);
        }
        if ty.is_int() && r.chance(12) {
            f.kind = Conv::Radix(*r.pick(&['x', 'X', 'b', 'o']));
            f.alt = r.chance(50);
        }
        if ty.big() && ty != Ty::Str || r.chance(75) {
            return f;
        }
        f.width = r.chance(85).then(|| *r.pick(&[1, 2, 3, 5, 8, 12, 20]));
        if r.chance(55) {
            f.align = Some(*r.pick(&['<', '^', '>']));
            f.fill = r.chance(50).then(|| *r.pick(&['*', '-', '0', '.', ' ', 'é', '#', '<', '_']));
        }
        if ty.is_int() || ty.is_float() {
            f.plus = r.chance(25);
            f.zero = f.width.is_some() && r.chance(25);
        } else if r.chance(20) {
            f.digits = Some(r.below(5) as u8);
        }
        f
    }
    /// What stands between the brackets of a print macro. Sets `barrier`, for the caller to put back.
    pub(super) fn parts_to_print(&mut self, d: u32) -> Vec<Part> {
        let mut parts = vec![];
        let texts = ["v=", " ", ", ", "{", "}", "{}", "a\"b", "\\", "\t", "é→ ", "100% ", "\n", ": ", "'"];
        let count = self.r.below(4);
        let n = self.locks.len();
        if count > 1 {
            self.barrier = self.scope.len();
        }
        for _ in 0..count {
            if self.r.chance(60) {
                parts.push(Part::Text(self.r.pick(&texts).to_string()));
            }
            // `{_0}` is a legal name for a variable, but not for an argument.
            let vars: Vec<usize> = self
                .visible()
                .into_iter()
                .filter(|&i| {
                    let l = &self.scope[i];
                    !matches!(l.mode, Mode::Slice | Mode::SliceMut) && var_name(l.v) != "_0" && l.v != SELF && self.p.debug(l.ty) && self.allowed(&(i, vec![]), Use::Read)
                })
                .collect();
            if self.r.chance(35) && !vars.is_empty() {
                let i = *self.r.pick(&vars);
                let l = self.scope[i].clone();
                self.hold(&(i, vec![]), false);
                parts.push(Part::Name(l.v, self.format(l.ty)));
                continue;
            }
            let (e, ty) = match self.r.below(20) {
                0..13 => {
                    let ty = self.scalar();
                    (self.expr(ty, d.min(2)), ty)
                }
                13..16 => (self.look(false, d.min(1)), Ty::Text),
                _ => {
                    let ty = any_type(self.r, self.p, 100).filter(|t| self.p.debug(*t)).unwrap_or(Ty::Str);
                    (self.shown(ty, d.min(2)), ty)
                }
            };
            parts.push(Part::Arg(e, self.format(ty)));
        }
        self.locks.truncate(n);
        parts
    }
    /// A place, borrowed, or a value without one.
    pub(super) fn shown(&mut self, ty: Ty, d: u32) -> Expr {
        match self.choose(Use::Read, &|t| t == ty) {
            Some(s) if self.r.chance(75) => {
                let e = self.place(&s, 1);
                self.hold(&s.at, false);
                e
            }
            _ => self.temporary(ty, d),
        }
    }
    pub(super) fn print(&mut self, d: u32) -> Expr {
        let old = self.barrier;
        let parts = self.parts_to_print(d);
        self.barrier = old;
        Expr::Print(To { line: self.r.chance(75), err: self.r.chance(6) }, parts)
    }
}

/// The whole of what a part was cut from.
fn whole_of(e: Expr) -> Expr {
    if let Expr::Sub(a, ..) = e { *a } else { e }
}
