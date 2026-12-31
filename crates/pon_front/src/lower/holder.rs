//! The methods of `Option` and `Result`, and the others that give one.
use super::*;
use crate::builtin::{Gives, METHODS};
use list::Item;

impl Lower<'_, '_, '_> {
    /// Evaluate a value of type `t` into a place of its own.
    fn aside(&mut self, id: u32, t: Tv) -> Place {
        let p = self.new_place(t, false);
        self.expr_into(id, p, t);
        p
    }
    /// Give a reference to a place, where `t` is the type of the reference.
    fn refer(&mut self, p: Place, t: Tv, to: To) -> Value {
        let (at, l) = (self.address(p), self.new_local(Ty::Usize));
        self.emit(Inst::Set(l, at));
        self.hand(Place::Locals(l.0), t, to, false)
    }

    // -------------------------------------------- Methods of them

    pub(super) fn holder_method(&mut self, id: u32, n: Node, to: To) -> Value {
        let (t, result) = (self.ty(n.a), self.c.ty(id));
        let arg = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        let later = CF | if arg == NONE { 0 } else { self.flags(arg) };
        match n.op {
            method::IS_SOME | method::IS_NONE | method::IS_OK | method::IS_ERR => {
                let p = self.place(n.a, false);
                let v = if matches!(n.op, method::IS_SOME | method::IS_ERR) { self.second(p, t) } else { let shape = self.shape(t); self.is_way(p, &shape, 0) };
                self.finish(v, to)
            }
            method::TAKE | method::REPLACE_VALUE | method::INSERT_VALUE => {
                let p = self.place(n.a, n.op == method::INSERT_VALUE);
                let p = self.stable(p, later);
                let (home, value) = self.field(p, t, 0);
                let new = if arg == NONE { Place::Zero } else { self.aside(arg, value) };
                let out = if n.op == method::INSERT_VALUE && self.cleanup {
                    // The new value is there before the old one goes away.
                    let out = self.new_place(t, false);
                    self.copy(p, out, t);
                    self.stable(out, 0)
                } else if n.op == method::INSERT_VALUE { self.drop_value(p, t); Place::Zero } else { let out = self.target(to, t); self.copy(p, out, t); out };
                let shape = self.shape(t);
                self.put_way(p, &shape, (arg != NONE) as u32);
                if arg != NONE { self.copy(new, home, value) }
                if n.op == method::INSERT_VALUE && self.cleanup { self.drop_value(out, t) }
                if n.op == method::INSERT_VALUE { return self.refer(home, result, to) }
                self.landed(out, t, to);
                NO_VALUE
            }
            method::AS_REF | method::AS_MUT | method::AS_DEREF => {
                if n.op != method::AS_MUT { self.borrowed = whole_of(&self.p, n.a) }
                let p = self.place(n.a, n.op != method::AS_DEREF);
                let p = self.stable(p, CF);
                let out = self.target(to, result);
                let out = self.stable(out, CF);
                let (cond, shape) = (self.second(p, t), self.shape(result));
                let option = self.tt.kind(t) == Some(Kind::Option);
                let ((from, value), (home, _)) = (self.field(p, t, 0), self.field(out, result, 0));
                if n.op == method::AS_DEREF {
                    // What an empty one has there is copied, but not looked at.
                    let (at, len) = (self.word(from, 0), self.word(from, if value == REF_STR { 1 } else { 2 }));
                    self.set_word(home, 0, at);
                    self.set_word(home, 1, len);
                    self.put_second(out, &shape, cond);
                } else if option || matches!(shape.coding, Coding::Tag { .. }) && from == self.field(p, t, 1).0 && home == self.field(out, result, 1).0 {
                    let at = self.address(from);
                    self.set_word(home, 0, at);
                    self.put_second(out, &shape, cond);
                } else {
                    let (fine, wrong, join) = (self.label(), self.label(), self.label());
                    self.end(Term::Branch { cond, then: wrong, els: fine });
                    for (i, label) in [fine, wrong].into_iter().enumerate() {
                        self.place_label(label);
                        let ((from, _), (home, _)) = (self.field(p, t, i as u32), self.field(out, result, i as u32));
                        self.put_way(out, &shape, i as u32);
                        let at = self.address(from);
                        self.set_word(home, 0, at);
                        self.jump(join);
                    }
                    self.place_label(join);
                }
                self.landed(out, result, to);
                NO_VALUE
            }
            _ => self.use_up(id, n, (t, result), arg, to),
        }
    }

    /// A method that takes its `Option` or `Result`, of type `t`, by value.
    fn use_up(&mut self, id: u32, n: Node, (t, result): (Tv, Tv), arg: u32, to: To) -> Value {
        let later = CF | if arg == NONE { 0 } else { self.flags(arg) };
        let is_ref = self.tt.is_ref(self.c.ty(n.a));
        // It may stay where it is if nothing changes it or leaves it behind before it is looked at.
        let panics = self.cleanup && arg != NONE && !matches!(self.p.nodes[arg as usize].kind, K::Str | K::Lit | K::Path) && self.tt.owns(&self.c.vars, t);
        let there = is_ref || !panics && self.is_place(n.a) && later & ASG == 0 && (later & JUMP == 0 || !self.tt.owns(&self.c.vars, t));
        let p = if there { self.place(n.a, false) } else { self.aside(n.a, t) };
        let mut p = self.stable(p, later);
        if is_ref && later & ASG != 0 { let q = self.new_place(t, false); self.copy(p, q, t); p = q }
        let (moved, fresh) = (there && !is_ref, self.cleanup && !there);
        let flight = !moved && (panics || later & JUMP != 0);
        if flight { self.own_part(p, t) }
        let message = METHODS[n.op as usize].args.first() == Some(&method::Arg::Text);
        let (mut with, mut text, mut given) = (Place::Zero, None, UNIT);
        if message {
            if self.p.nodes[arg as usize].kind != K::Str { let v = self.view(arg); text = Some(self.steady(v, CF)) }
        } else if arg != NONE {
            given = match n.op { method::UNWRAP_OR => self.c.vars.settle(self.tt.parts(t, self.tt.kind(t).unwrap_or(Kind::Option))[0]), method::OK_OR | method::AND => self.c.ty(arg), _ => t };
            with = self.aside(arg, given);
        }
        if flight { self.disown(p) }
        let option = self.tt.kind(t) == Some(Kind::Option);
        // The part that is there if there is no value.
        let error = !option as u32;
        let used = self.spread(id, to);
        let (value, other, join) = (self.label(), self.label(), self.label());
        let cond = self.second(p, t);
        self.end(if option { Term::Branch { cond, then: value, els: other } } else { Term::Branch { cond, then: other, els: value } });
        let some = |l: &mut Self, part: u32| { let (from, ty) = l.field(p, t, part); let (from, moved) = l.let_go_first(p, t, (from, ty), moved); l.wrap(result, 1, from, ty, moved, used) };
        let none = |l: &mut Self| l.wrap(result, 0, Place::Zero, UNIT, false, used);
        for (label, there) in [(value, true), (other, false)] {
            self.place_label(label);
            let (base, floor) = self.scope();
            // What of the two is not part of the result is freed first.
            let part = if there { 0 } else { error };
            let gone = match n.op {
                method::UNWRAP_OR | method::OK => !there,
                method::AND | method::ERR => there,
                _ => false,
            };
            if gone && (there || !option) { self.lose(p, t, part, moved) }
            if match n.op { method::UNWRAP_OR | method::OK_OR | method::OR => there, method::AND => !there, _ => false } { self.drop_value(with, given) }
            match (n.op, there) {
                (method::UNWRAP | method::EXPECT | method::UNWRAP_OR | method::UNWRAP_OR_DEFAULT, true) | (method::UNWRAP_ERR | method::EXPECT_ERR, false) => {
                    let (from, ty) = self.field(p, t, part);
                    let (from, moved) = self.let_go_first(p, t, (from, ty), moved);
                    self.hand(from, ty, used, moved);
                }
                (method::UNWRAP | method::EXPECT | method::UNWRAP_ERR | method::EXPECT_ERR, _) => {
                    // A temporary one goes away after the message.
                    let (from, _) = self.failed((p, t, part), moved && !option, fresh && !option);
                    self.disappoint(n, (p, t, from, part), arg, text)
                }
                (method::UNWRAP_OR_DEFAULT, _) => {
                    let q = self.new_place(result, false);
                    let kept = self.drops.len();
                    let (from, aside) = self.failed((p, t, part), moved && !option, fresh && !option);
                    self.default_value(q, result);
                    self.drops.truncate(kept);
                    if aside { let ty = self.field(p, t, part).1; self.drop_value(from, ty) } else if !option { self.lose(p, t, part, moved) }
                    self.hand(q, result, used, false);
                }
                (method::OK_OR, true) => { let (from, ty) = self.field(p, t, 0); let (from, moved) = self.let_go_first(p, t, (from, ty), moved); self.wrap(result, 0, from, ty, moved, used) }
                (method::OK_OR, false) => self.wrap(result, 1, with, given, false, used),
                (method::OK, true) | (method::ERR, false) => some(self, part),
                (method::OK, false) | (method::ERR, true) | (method::AND, false) => none(self),
                (method::OR, true) => { self.deliver(p, t, used, moved); }
                (method::XOR, true) => {
                    // Only one of the two may be there.
                    let (both, one) = (self.label(), self.label());
                    let cond = self.second(with, t);
                    self.end(Term::Branch { cond, then: both, els: one });
                    self.place_label(both);
                    let kept = self.drops.len();
                    if self.cleanup { self.own_part(with, given) }
                    self.lose(p, t, 0, moved);
                    self.drops.truncate(kept);
                    self.drop_value(with, given);
                    none(self);
                    self.unwind(base);
                    self.jump(join);
                    self.place_label(one);
                    self.deliver(p, t, used, moved);
                }
                (method::COPIED | method::CLONED, false) => none(self),
                (method::COPIED | method::CLONED, true) => {
                    let (from, ty) = self.field(p, t, 0);
                    let inner = self.tt.get(ty).map_or(UNIT, |d| self.c.vars.settle(d.elem));
                    let from = self.led(from, ty);
                    let from = self.stable(from, CF);
                    let q = self.new_place(inner, false);
                    self.clone_value(from, q, inner);
                    self.wrap(result, 1, q, inner, false, used);
                }
                _ => { self.hand(with, given, used, false); }
            }
            self.unwind(base);
            self.floor = floor;
            self.jump(join);
        }
        self.place_label(join);
        self.gather(to, used)
    }
    /// The part of the value of type `t` at `p` that is not what was wanted. What follows may panic, and frees it then
    /// before all variables, as it was given away. Gives where it is, and whether that is a place of its own.
    fn failed(&mut self, (p, t, part): (Place, Tv, u32), moved: bool, fresh: bool) -> (Place, bool) {
        let (from, ty) = self.field(p, t, part);
        let ty = self.c.vars.settle(ty);
        let aside = moved && self.cleanup && self.tt.observable_drop(&self.c.vars, ty);
        let at = if aside { self.new_place(ty, false) } else { from };
        if aside {
            self.copy(from, at, ty);
            if self.let_go(p, t, ty, true) { self.forget(from, ty) }
        }
        if aside || fresh { self.own_part(at, ty) }
        (at, aside)
    }
    /// Free a part of the value of type `t` at `p`.
    fn lose(&mut self, p: Place, t: Tv, part: u32, moved: bool) {
        let (from, ty) = self.field(p, t, part);
        if moved && self.cleanup && self.tt.owns(&self.c.vars, ty) {
            // If that panics, nobody else may free it once more.
            let aside = self.new_place(ty, false);
            self.copy(from, aside, ty);
            if self.let_go(p, t, ty, true) { self.forget(from, ty) }
            return self.drop_value(aside, ty)
        }
        self.drop_value(from, ty);
        if self.let_go(p, t, ty, moved) { self.forget(from, ty) }
    }
    /// Give a variant of `result` with the value of type `t` at `from`.
    fn wrap(&mut self, result: Tv, way: u32, from: Place, t: Tv, moved: bool, to: To) {
        let out = self.target(to, result);
        self.set_way(out, result, way);
        // Only the variant without values has none.
        let option = self.tt.kind(result) == Some(Kind::Option);
        if !(option && way == 0) {
            let home = self.field(out, result, if option { 0 } else { way }).0;
            self.copy(from, home, t);
            if moved { self.forget(from, t) }
        }
        self.landed(out, result, to);
    }
    /// Panic because there is no such value. `part`: the number of what is there instead.
    fn disappoint(&mut self, n: Node, (p, t, from, part): (Place, Tv, Place, u32), arg: u32, text: Option<View>) {
        let pos = self.pos(self.name_site(n));
        let what = match n.op {
            method::UNWRAP if self.tt.kind(t) == Some(Kind::Option) => Some("called `Option::unwrap()` on a `None` value"),
            method::UNWRAP => Some("called `Result::unwrap()` on an `Err` value: "),
            method::UNWRAP_ERR => Some("called `Result::unwrap_err()` on an `Ok` value: "),
            _ => None,
        };
        if self.tt.kind(t) == Some(Kind::Option) {
            if let Some(v) = text {
                let [addr, len] = self.both(v);
                self.emit(Inst::PanicBytes { addr, len, pos });
                return self.end(Term::Unreachable);
            }
            let msg = match what { Some(s) => self.string(s), None => self.p.nodes[arg as usize].a };
            return if what.is_none() && pon_ir::cleanup() { self.panic_with_text(msg, pos) } else { self.panic(msg, pos) };
        }
        let out = self.new_text();
        match (what, text) {
            (Some(s), _) => self.say_text(out, s),
            (None, Some(v)) => self.append(out, v),
            _ => self.say(out, self.p.nodes[arg as usize].a),
        }
        if what.is_none() { self.say_text(out, ": ") }
        let ty = self.field(p, t, part).1;
        let ty = self.c.vars.settle(ty);
        self.message(self.own_debug(ty), pos, |l| l.show_at(out, from, ty, text::DEBUG));
        self.panic_with(out, pos);
    }

    // -------------------------------------------- Methods that give one

    /// Give a variant of `result` as `cond` says: `Some` or `None`. `fill` writes the value, which
    /// nobody looks at if there is none.
    pub(super) fn perhaps(&mut self, result: Tv, cond: Value, to: To, fill: impl FnOnce(&mut Self, Place)) -> Value {
        let (out, shape) = (self.target(to, result), self.shape(result));
        // Choosing between two numbers takes blocks.
        let out = if matches!(shape.coding, Coding::Niche { .. }) { self.stable(out, CF) } else { out };
        let home = self.field(out, result, 0).0;
        fill(self, home);
        self.put_second(out, &shape, cond);
        self.landed(out, result, to);
        NO_VALUE
    }
    /// The same with a block for each. `fill` gives the place of a value and its type.
    pub(super) fn if_so(&mut self, result: Tv, cond: Value, to: To, fill: impl FnOnce(&mut Self) -> (Place, Tv)) -> Value {
        let (yes, no, join) = (self.label(), self.label(), self.label());
        self.end(Term::Branch { cond, then: yes, els: no });
        let (base, floor) = self.scope();
        self.place_label(yes);
        let (from, t) = fill(self);
        self.wrap(result, 1, from, t, false, to);
        self.unwind(base);
        self.jump(join);
        self.place_label(no);
        self.wrap(result, 0, Place::Zero, UNIT, false, to);
        self.unwind(base);
        self.floor = floor;
        self.jump(join);
        self.place_label(join);
        NO_VALUE
    }

    /// Is this a method of a list, text or character that gives an `Option` or `Result`?
    pub(super) fn gives_holder(op: u8) -> bool {
        matches!(METHODS[op as usize].gives, Gives::SomeElem | Gives::SomePart | Gives::SomePartMut | Gives::SomeUsize | Gives::SomeU32 | Gives::SomeChar
            | Gives::SomeText | Gives::SomePair | Gives::Found | Gives::Parsed)
    }
    pub(super) fn search(&mut self, id: u32, n: Node, to: To) -> Value {
        let (t, result) = (self.ty(n.a), self.c.ty(id));
        let arg = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        let flags = if arg == NONE { 0 } else { self.flags(arg) };
        // A result of one scalar is no value either.
        let to = if matches!(to, To::Value) { To::Nowhere } else { to };
        match n.op {
            method::POP => {
                let p = self.place(n.a, false);
                let p = self.stable(p, CF);
                let (len, zero) = (self.word(p, 2), self.constant(Ty::Usize, 0));
                let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a: len, b: zero });
                return self.if_so(result, cond, to, |l| {
                    let elem = l.elem(t);
                    let e = l.layout(elem);
                    let (len, one) = (l.word(p, 2), l.constant(Ty::Usize, 1));
                    let last = l.plain(BinOp::Sub, Ty::Usize, len, one);
                    l.set_word(p, 2, last);
                    let list = l.contents(p, 0);
                    (l.scaled(list, last, e), elem)
                });
            }
            method::TO_DIGIT | method::FROM_DIGIT | method::FROM_U32 => return self.digit(n, result, arg, to),
            _ => {}
        }
        let v = self.view(n.a);
        let v = self.steady(v, flags);
        if self.is_text(t) { return self.search_text(n, v, result, arg, to) }
        let elem = self.elem(t);
        let e = self.layout(elem);
        match n.op {
            method::BINARY_SEARCH => self.binary_search(v, elem, (arg, result), to),
            method::GET | method::GET_MUT if self.p.nodes[arg as usize].kind == K::Range => {
                let (from, to_, closed) = self.range(arg, v);
                let len = self.held(v.len);
                let end = self.compare_words(if closed { CmpOp::Lt } else { CmpOp::Le }, to_, len);
                let (a, b) = (self.take(from), self.end_of(to_, closed));
                let start = self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::Usize, a, b });
                let cond = self.plain(BinOp::And, Ty::Bool, end, start);
                let count = self.plain(BinOp::Sub, Ty::Usize, b, a);
                let at = self.scaled(v.at, a, e);
                let at = self.address(at);
                self.perhaps(result, cond, to, |l, home| l.set_part(home, at, count))
            }
            _ => {
                let (index, cond) = match n.op {
                    method::GET | method::GET_MUT => {
                        let (i, len) = (self.expr(arg, To::Value), self.length(v.len));
                        (i, self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: i, b: len }))
                    }
                    _ => {
                        let (len, zero) = (self.length(v.len), self.constant(Ty::Usize, 0));
                        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a: len, b: zero });
                        let first = matches!(n.op, method::FIRST | method::FIRST_MUT);
                        (if first { zero } else { let one = self.constant(Ty::Usize, 1); self.plain(BinOp::Sub, Ty::Usize, len, one) }, cond)
                    }
                };
                let at = self.scaled(v.at, index, e);
                let at = self.address(at);
                self.perhaps(result, cond, to, |l, home| l.set_word(home, 0, at))
            }
        }
    }
    /// The ends of a range that is an argument, and whether the second is in it.
    fn range(&mut self, id: u32, v: View) -> (Held, Held, bool) {
        let r = self.p.nodes[id as usize];
        let from = if r.a == NONE { Held::Num(0) } else { self.number(r.a, if r.b == NONE { 0 } else { self.flags(r.b) }) };
        let to = if r.b == NONE { self.held(v.len) } else { self.number(r.b, 0) };
        (from, to, r.op == range::CLOSED)
    }

    /// Look for something in a sorted list, step by step as rustc's library does, since that
    /// decides which of several equal elements is found.
    fn binary_search(&mut self, v: View, elem: Tv, (arg, result): (u32, Tv), to: To) -> Value {
        let e = self.layout(elem);
        let x = self.sought(arg, elem);
        let v = self.steady(v, CF);
        let (base, size) = (self.new_local(Ty::Usize), self.new_local(Ty::Usize));
        // How the element with an index compares to what is looked for.
        let test = |l: &mut Self, i: Value, op: CmpOp| {
            let p = l.scaled(v.at, i, e);
            match x {
                Item::Scalar(h) => { let (a, b) = (l.load(p, machine(elem)), l.take(h)); l.emit(Inst::Cmp { op, ty: machine(elem), a, b }) }
                Item::Big(g) if is_128_ty(elem) => {
                    let (a, b) = (l.load128(p), l.load128(g.at));
                    l.cmp128(op, elem == I128, a, b)
                }
                Item::Big(g) => {
                    let (a, b) = (l.view_at(p, elem), l.view_at(g.at, elem));
                    let args = l.both(a).into_iter().chain(l.both(b)).collect();
                    let (a, b) = (l.run(f::order_text, args, Ty::I32), l.constant(Ty::I32, 0));
                    l.emit(Inst::Cmp { op, ty: Ty::I32, a, b })
                }
            }
        };
        let (zero, len) = (self.constant(Ty::Usize, 0), self.length(v.len));
        self.emit(Inst::Set(base, zero));
        self.emit(Inst::Set(size, len));
        let (head, body, higher, on, exit) = (self.label(), self.label(), self.label(), self.label(), self.label());
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let (a, one) = (self.emit(Inst::Get(size)), self.constant(Ty::Usize, 1));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Gt, ty: Ty::Usize, a, b: one });
        self.end(Term::Branch { cond, then: body, els: exit });
        self.place_label(body);
        let half = |l: &mut Self| { let (n, two) = (l.emit(Inst::Get(size)), l.constant(Ty::Usize, 2)); (n, l.plain(BinOp::Div, Ty::Usize, n, two)) };
        let (_, h) = half(self);
        let b = self.emit(Inst::Get(base));
        let middle = self.plain(BinOp::Add, Ty::Usize, b, h);
        let kept = self.keep_as(middle, Ty::Usize);
        let cond = test(self, middle, CmpOp::Le);
        self.end(Term::Branch { cond, then: higher, els: on });
        self.place_label(higher);
        let m = self.take(kept);
        self.emit(Inst::Set(base, m));
        self.jump(on);
        self.place_label(on);
        let (n, h) = half(self);
        let n = self.plain(BinOp::Sub, Ty::Usize, n, h);
        self.emit(Inst::Set(size, n));
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
        let (some, found, none, less, join) = (self.label(), self.label(), self.label(), self.label(), self.label());
        let (a, zero) = (self.length(v.len), self.constant(Ty::Usize, 0));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a, b: zero });
        self.end(Term::Branch { cond, then: some, els: none });
        self.place_label(some);
        let i = self.emit(Inst::Get(base));
        let cond = test(self, i, CmpOp::Eq);
        self.end(Term::Branch { cond, then: found, els: less });
        self.place_label(found);
        self.wrap(result, 0, Place::Locals(base.0), USIZE, false, to);
        self.jump(join);
        self.place_label(less);
        let i = self.emit(Inst::Get(base));
        let after = test(self, i, CmpOp::Lt);
        let after = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::Usize, a: after });
        let i = self.plain(BinOp::Add, Ty::Usize, i, after);
        self.emit(Inst::Set(base, i));
        self.jump(none);
        self.place_label(none);
        self.wrap(result, 1, Place::Locals(base.0), USIZE, false, to);
        self.jump(join);
        self.place_label(join);
        NO_VALUE
    }

    /// A method of the text `v`.
    fn search_text(&mut self, n: Node, v: View, result: Tv, arg: u32, to: To) -> Value {
        let text = |l: &mut Self| l.both(v).to_vec();
        match n.op {
            method::FIND | method::RFIND | method::SPLIT_ONCE | method::RSPLIT_ONCE => {
                let p = self.pattern(arg);
                let byte = self.single_byte(p);
                let ([at, len], [b, m]) = (self.both(v), self.both(p));
                let i = if matches!(n.op, method::FIND | method::SPLIT_ONCE) { let from = self.constant(Ty::Usize, 0); self.find(v, p, byte, from) }
                    else { self.run(f::rfind, vec![at, len, b, m], Ty::Usize) };
                let none = self.constant(Ty::Usize, u64::MAX);
                let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a: i, b: none });
                self.perhaps(result, cond, to, |l, home| {
                    if matches!(n.op, method::FIND | method::RFIND) { return l.store(home, Ty::Usize, i) }
                    let after = l.plain(BinOp::Add, Ty::Usize, i, m);
                    let (from, left) = (l.plain(BinOp::Add, Ty::Usize, at, after), l.plain(BinOp::Sub, Ty::Usize, len, after));
                    l.set_part(home, at, i);
                    l.set_part(Self::part(home, 16, 2), from, left);
                })
            }
            method::STRIP_PREFIX | method::STRIP_SUFFIX => {
                let p = self.pattern(arg);
                // Comparing ends the block if the pattern is a literal, whose length is known.
                let v = self.steady(v, CF);
                let prefix = n.op == method::STRIP_PREFIX;
                let cond = self.matches(v, p, Some(if prefix { method::STARTS_WITH } else { method::ENDS_WITH }));
                let ([at, len], m) = (self.both(v), self.length(p.len));
                let left = self.plain(BinOp::Sub, Ty::Usize, len, m);
                let at = if prefix { self.plain(BinOp::Add, Ty::Usize, at, m) } else { at };
                self.perhaps(result, cond, to, |l, home| l.set_part(home, at, left))
            }
            method::TEXT_GET => {
                let (from, end, closed) = self.range(arg, v);
                let mut args = text(self);
                let at = args[0];
                args.extend([self.take(from), self.take(end), self.constant(Ty::Bool, closed as u64)]);
                let bad = self.run(f::bad_cut, args, Ty::Bool);
                let cond = self.emit(Inst::Not { ty: Ty::Bool, a: bad });
                let (a, b) = (self.take(from), self.end_of(end, closed));
                let (at, len) = (self.plain(BinOp::Add, Ty::Usize, at, a), self.plain(BinOp::Sub, Ty::Usize, b, a));
                self.perhaps(result, cond, to, |l, home| l.set_part(home, at, len))
            }
            method::PARSE => {
                let of = self.c.vars.settle(self.tt.parts(result, Kind::Result)[0]);
                self.parse(v, (of, result), to)
            }
            _ => {
                let mut args = text(self);
                let f = match n.op { method::FIRST_CHAR => f::first_char, method::LAST_CHAR => f::last_char, _ => { args.push(self.expr(arg, To::Value)); f::nth_char } };
                let c = self.run(f, args, Ty::U32);
                self.character(result, c, to)
            }
        }
    }
    /// `Some` of the character `c`, or `None` if it is the number after the last one.
    fn character(&mut self, result: Tv, c: Value, to: To) -> Value {
        let none = self.constant(Ty::U32, 0x110000);
        if matches!(self.shape(result).coding, Coding::Niche { start: 0x110000, .. }) {
            let out = self.target(to, result);
            self.store(self.field(out, result, 0).0, Ty::U32, c);
            self.landed(out, result, to);
            return NO_VALUE;
        }
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U32, a: c, b: none });
        self.perhaps(result, cond, to, |l, home| l.store(home, Ty::U32, c))
    }

    /// `text.parse::<of>()`
    fn parse(&mut self, v: View, (of, result): (Tv, Tv), to: To) -> Value {
        if is_128_ty(of) {
            let mut args = self.both(v).to_vec();
            args.push(self.constant(Ty::Bool, (of == I128) as u64));
            let slot = self.new_slot(of);
            let wrong = self.new_slot(U32);
            args.extend([self.address(slot), self.address(wrong)]);
            self.run(f::parse_u128, args, Ty::Unit);
            let kind = self.new_local(Ty::U8);
            let (cond, one) = (self.load(wrong, Ty::U32), self.constant(Ty::U32, 1));
            let k = self.plain(BinOp::Sub, Ty::U32, cond, one);
            let k = self.emit(Inst::Cast { from: Ty::U32, to: Ty::U8, a: k });
            self.emit(Inst::Set(kind, k));
            let zero = self.constant(Ty::U32, 0);
            let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U32, a: cond, b: zero });
            let (bad, good, join) = (self.label(), self.label(), self.label());
            self.end(Term::Branch { cond, then: bad, els: good });
            for (label, way, from, t) in [(bad, 1, Place::Locals(kind.0), U8), (good, 0, slot, of)] {
                self.place_label(label);
                self.wrap(result, way, from, t, false, to);
                self.jump(join);
            }
            self.place_label(join);
            return NO_VALUE;
        }
        let ty = machine(of);
        let mut args = self.both(v).to_vec();
        let (f, gives) = match of { BOOL => (f::parse_bool, Ty::Bool), CHAR => (f::parse_char, Ty::U32), F64 => (f::parse_f64, Ty::F64), F32 => (f::parse_f32, Ty::F32), _ => (f::parse_int, Ty::U64) };
        if f == f::parse_int {
            let (most, signed) = limit(of);
            args.extend([self.constant(Ty::U64, most), self.constant(Ty::Bool, signed as u64)]);
        }
        // There it writes 0, or 1 more than the number of what is wrong.
        let wrong = self.new_slot(U32);
        args.push(self.address(wrong));
        let v = self.run(f, args, gives);
        let v = if f == f::parse_int && ty != gives { self.emit(Inst::Cast { from: gives, to: ty, a: v }) } else { v };
        let (value, kind) = (self.new_local(ty), self.new_local(Ty::U8));
        self.emit(Inst::Set(value, v));
        let (cond, one) = (self.load(wrong, Ty::U32), self.constant(Ty::U32, 1));
        let k = self.plain(BinOp::Sub, Ty::U32, cond, one);
        let k = self.emit(Inst::Cast { from: Ty::U32, to: Ty::U8, a: k });
        self.emit(Inst::Set(kind, k));
        let zero = self.constant(Ty::U32, 0);
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U32, a: cond, b: zero });
        let (bad, good, join) = (self.label(), self.label(), self.label());
        self.end(Term::Branch { cond, then: bad, els: good });
        for (label, way, from, t) in [(bad, 1, kind, U8), (good, 0, value, of)] {
            self.place_label(label);
            self.wrap(result, way, Place::Locals(from.0), t, false, to);
            self.jump(join);
        }
        self.place_label(join);
        NO_VALUE
    }

    /// `c.to_digit(radix)`, `char::from_digit(n, radix)` and `char::from_u32(n)`.
    fn digit(&mut self, n: Node, result: Tv, arg: u32, to: To) -> Value {
        if n.op == method::FROM_U32 {
            let a = self.expr(n.a, To::Value);
            let cond = self.run(f::is_char, vec![a], Ty::Bool);
            return self.perhaps(result, cond, to, |l, home| l.store(home, Ty::U32, a));
        }
        let known = known_index(self.p.nodes[arg as usize]).is_some_and(|r| (2..=36).contains(&r));
        let a = self.hold(n.a, self.flags(arg) | if known { 0 } else { CF });
        let radix = self.expr(arg, To::Value);
        let radix = if known { Held::Now(radix) } else { self.keep_as(radix, Ty::U32) };
        let from = n.op == method::FROM_DIGIT;
        if !known {
            let pos = Pos::LIBRARY;
            let (a, low, high) = (self.take(radix), self.constant(Ty::U32, if from { 0 } else { 2 }), self.constant(Ty::U32, if from { 36 } else { 34 }));
            let a = self.plain(BinOp::Sub, Ty::U32, a, low);
            let cond = self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::U32, a, b: high });
            self.check_text(cond, if from { "from_digit: radix is too high (maximum 36)" } else { "to_digit: invalid radix -- radix must be in the range 2 to 36 inclusive" }, pos);
        }
        let (a, b) = (self.take(a), self.take(radix));
        if from {
            let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U32, a, b });
            let c = self.run(f::digit_char, vec![a], Ty::U32);
            return self.perhaps(result, cond, to, |l, home| l.store(home, Ty::U32, c));
        }
        let d = self.run(f::digit, vec![a], Ty::U32);
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U32, a: d, b });
        self.perhaps(result, cond, to, |l, home| l.store(home, Ty::U32, d))
    }

    // -------------------------------------------- Integers

    /// The result of an operation that may not fit its type, and whether it does.
    fn exact(&mut self, op: BinOp, ty: Ty, a: Value, b: Value) -> (Value, Value) {
        if ty.bits() < 64 {
            // The true result fits in 64 bits.
            let (x, y) = (self.emit(Inst::Cast { from: ty, to: Ty::I64, a }), self.emit(Inst::Cast { from: ty, to: Ty::I64, a: b }));
            let all = self.plain(op, Ty::I64, x, y);
            let v = self.emit(Inst::Cast { from: Ty::I64, to: ty, a: all });
            let back = self.emit(Inst::Cast { from: ty, to: Ty::I64, a: v });
            return (v, self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::I64, a: all, b: back }));
        }
        let v = self.plain(op, ty, a, b);
        let ok = match (op, ty.is_signed()) {
            (BinOp::Add, false) => self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a: v, b: a }),
            (BinOp::Sub, false) => self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a, b }),
            (BinOp::Mul, false) => {
                let args = if ty == Ty::U64 { vec![a, b] } else { [a, b].map(|a| self.emit(Inst::Cast { from: ty, to: Ty::U64, a })).to_vec() };
                self.run(f::product_fits, args, Ty::Bool)
            }
            (BinOp::Mul, true) => self.run(f::signed_product_fits, vec![a, b], Ty::Bool),
            (_, true) => {
                // It is wrong if its sign is that of neither operand; for `-`, of `b` turned around.
                let x = self.plain(BinOp::Xor, ty, a, v);
                let y = self.plain(BinOp::Xor, ty, if op == BinOp::Add { b } else { a }, if op == BinOp::Add { v } else { b });
                let both = self.plain(BinOp::And, ty, x, y);
                let zero = self.constant(ty, 0);
                self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a: both, b: zero })
            }
            _ => NO_VALUE,
        };
        (v, ok)
    }
    /// `v`, or `other` unless `cond` holds.
    fn either(&mut self, ty: Ty, cond: Value, v: Value, other: Value) -> Value {
        let result = self.new_local(ty);
        self.emit(Inst::Set(result, v));
        let other = self.keep_as(other, ty);
        let (not, join) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: join, els: not });
        self.place_label(not);
        let v = self.take(other);
        self.emit(Inst::Set(result, v));
        self.jump(join);
        self.place_label(join);
        self.emit(Inst::Get(result))
    }
    /// All bits set if `a` is negative, otherwise none.
    fn sign(&mut self, ty: Ty, a: Value) -> Value {
        let by = self.constant(Ty::U64, ty.bits() as u64 - 1);
        self.plain(BinOp::Shr, ty, a, by)
    }

    pub(super) fn int_method(&mut self, id: u32, n: Node, to: To) -> Value {
        let (t, result) = (self.ty(n.a), self.c.ty(id));
        if is_128_ty(t) { return self.int_method128(id, n, to) }
        let ty = machine(t);
        let arg = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        let pos = self.pos(self.name_site(n));
        let power = matches!(n.op, method::POW | method::WRAPPING_POW | method::CHECKED_POW | method::SATURATING_POW);
        let known = [n.a, arg].map(|i| if power { known_index(self.p.nodes[i as usize]) } else { None });
        let held = self.hold(n.a, if arg == NONE { 0 } else { self.flags(arg) });
        let b = if arg == NONE { NO_VALUE } else { self.expr(arg, To::Value) };
        let a = self.take(held);
        let signed = ty.is_signed();
        let (most, least) = (limit(t).0, if signed { 1u64 << (ty.bits() - 1) } else { 0 });
        let ops = [BinOp::Add, BinOp::Sub, BinOp::Mul];
        let v = match n.op {
            method::CHECKED_ADD..=method::CHECKED_MUL | method::CHECKED_NEG => {
                let (v, ok) = if n.op == method::CHECKED_NEG { let zero = self.constant(ty, 0); self.exact(BinOp::Sub, ty, zero, a) } else { self.exact(ops[(n.op - method::CHECKED_ADD) as usize], ty, a, b) };
                return self.perhaps(result, ok, if matches!(to, To::Value) { To::Nowhere } else { to }, |l, home| l.store(home, ty, v));
            }
            method::OVERFLOWING_ADD..=method::OVERFLOWING_MUL => {
                let (v, ok) = self.exact(ops[(n.op - method::OVERFLOWING_ADD) as usize], ty, a, b);
                let over = self.emit(Inst::Not { ty: Ty::Bool, a: ok });
                let to = if matches!(to, To::Value) { To::Nowhere } else { to };
                let out = self.target(to, result);
                let ((x, _), (y, _)) = (self.field(out, result, 0), self.field(out, result, 1));
                self.store(x, ty, v);
                self.store(y, Ty::Bool, over);
                self.landed(out, result, to);
                return NO_VALUE;
            }
            method::SATURATING_ADD..=method::SATURATING_MUL => {
                let op = ops[(n.op - method::SATURATING_ADD) as usize];
                let (v, ok) = self.exact(op, ty, a, b);
                // The end of the type on the side where the true result is.
                let end = self.constant(ty, if op == BinOp::Sub { least } else { most });
                let end = if !signed { end } else {
                    let x = if op == BinOp::Mul { self.plain(BinOp::Xor, ty, a, b) } else { b };
                    let s = self.sign(ty, x);
                    self.plain(BinOp::Xor, ty, end, s)
                };
                self.either(ty, ok, v, end)
            }
            method::CHECKED_DIV | method::CHECKED_REM => {
                let zero = self.constant(ty, 0);
                let mut cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: zero });
                if signed {
                    let (min, one) = (self.constant(ty, least), self.constant(ty, u64::MAX));
                    let (x, y) = (self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a, b: min }), self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: one }));
                    let fits = self.plain(BinOp::Or, Ty::Bool, x, y);
                    cond = self.plain(BinOp::And, Ty::Bool, cond, fits);
                }
                let (a, b) = (self.keep_as(a, ty), self.keep_as(b, ty));
                let to = if matches!(to, To::Value) { To::Nowhere } else { to };
                return self.if_so(result, cond, to, |l| {
                    let (a, b) = (l.take(a), l.take(b));
                    let v = l.plain(if n.op == method::CHECKED_DIV { BinOp::Div } else { BinOp::Rem }, ty, a, b);
                    let p = l.new_local(ty);
                    l.emit(Inst::Set(p, v));
                    (Place::Locals(p.0), t)
                });
            }
            method::POW => {
                let (a, b) = (self.keep_as(a, ty), self.keep_as(b, Ty::U32));
                let (check, go) = (self.label(), self.label());
                let cond = self.emit(Inst::Checked);
                self.end(Term::Branch { cond, then: check, els: go });
                self.place_label(check);
                let (x, n) = (self.take(a), self.take(b));
                let fits = self.power_fits(t, (x, known[0]), (n, known[1]));
                self.check_text(fits, "attempt to exponentiate with overflow", Pos::LIBRARY);
                self.end(Term::Jump(go));
                self.place_label(go);
                let (a, b) = (self.take(a), self.take(b));
                self.power(ty, (a, known[0]), (b, known[1]))
            }
            method::WRAPPING_POW | method::CHECKED_POW | method::SATURATING_POW => {
                let v = self.power(ty, (a, known[0]), (b, known[1]));
                if n.op == method::WRAPPING_POW { return self.finish(v, to) }
                let ok = self.power_fits(t, (a, known[0]), (b, known[1]));
                if n.op == method::CHECKED_POW { return self.perhaps(result, ok, if matches!(to, To::Value) { To::Nowhere } else { to }, |l, home| l.store(home, ty, v)) }
                let mut end = self.constant(ty, most);
                if signed {
                    // It is negative for an odd power of a negative number.
                    let odd = self.emit(Inst::Cast { from: Ty::U32, to: ty, a: b });
                    let one = self.constant(ty, 1);
                    let odd = self.plain(BinOp::And, ty, odd, one);
                    let zero = self.constant(ty, 0);
                    let odd = self.plain(BinOp::Sub, ty, zero, odd);
                    let s = self.sign(ty, a);
                    let s = self.plain(BinOp::And, ty, s, odd);
                    end = self.plain(BinOp::Xor, ty, end, s);
                }
                self.either(ty, ok, v, end)
            }
            method::INT_ABS => {
                let zero = self.constant(ty, 0);
                let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty, a, b: zero });
                let r = self.new_local(ty);
                self.emit(Inst::Set(r, a));
                let (less, join) = (self.label(), self.label());
                self.end(Term::Branch { cond, then: less, els: join });
                self.place_label(less);
                let a = self.emit(Inst::Get(r));
                let v = self.emit(Inst::Neg { ty, a, trap: true, pos: Pos::LIBRARY });
                self.emit(Inst::Set(r, v));
                self.jump(join);
                self.place_label(join);
                self.emit(Inst::Get(r))
            }
            method::REM_EUCLID => {
                let r = self.emit(Inst::Bin { op: BinOp::Rem, ty, a, b, trap: true, pos });
                if !signed { return self.finish(r, to) }
                let zero = self.constant(ty, 0);
                let cond = self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a: r, b: zero });
                let s = self.sign(ty, b);
                let size = self.plain(BinOp::Xor, ty, b, s);
                let size = self.plain(BinOp::Sub, ty, size, s);
                let other = self.plain(BinOp::Add, ty, r, size);
                self.either(ty, cond, r, other)
            }
            _ => {
                if ty == Ty::F64 {
                    let v = self.run(if n.op == method::MIN { f::smaller } else { f::larger }, vec![a, b], ty);
                    return self.finish(v, to);
                }
                if ty == Ty::F32 {
                    let (a, b) = (self.emit(Inst::Cast { from: Ty::F32, to: Ty::F64, a }), self.emit(Inst::Cast { from: Ty::F32, to: Ty::F64, a: b }));
                    let v = self.run(if n.op == method::MIN { f::smaller } else { f::larger }, vec![a, b], Ty::F64);
                    let v = self.emit(Inst::Cast { from: Ty::F64, to: Ty::F32, a: v });
                    return self.finish(v, to);
                }
                let cond = self.emit(Inst::Cmp { op: if n.op == method::MIN { CmpOp::Le } else { CmpOp::Ge }, ty, a, b });
                self.either(ty, cond, a, b)
            }
        };
        self.finish(v, to)
    }

    /// Whether `a` to the power `n` is one of the numbers of the type `t`, where `a` or `n`
    /// or neither may be known.
    fn power_fits(&mut self, t: Tv, (a, base): (Value, Option<u64>), (n, times): (Value, Option<u64>)) -> Value {
        let ty = machine(t);
        let (most, signed) = (limit(t).0, ty.is_signed());
        let within = |size: u64, n: u64, most: u64| size < 2 || n < 64 && (size as u128).checked_pow(n as u32).is_some_and(|v| v <= most as u128);
        if let Some(n) = times {
            if n < 2 { return self.constant(Ty::Bool, 1) }
            // The largest number whose power fits: one bit after the other.
            let root = |most: u64| (0..64).rev().fold(0, |r, b| if within(r | 1 << b, n, most) { r | 1 << b } else { r });
            let (high, low) = (root(most), if signed { root(most + (n & 1)) } else { 0 });
            let least = self.constant(ty, low.wrapping_neg());
            let a = if low == 0 { a } else { self.plain(BinOp::Sub, ty, a, least) };
            let free = match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, Ty::I64 => Ty::U64, _ => ty };
            let a = if free == ty { a } else { self.emit(Inst::Cast { from: ty, to: free, a }) };
            let span = self.constant(free, high + low);
            return self.emit(Inst::Cmp { op: CmpOp::Le, ty: free, a, b: span });
        }
        if let Some(b) = base {
            let v = (b << (64 - ty.bits())) as i64 >> (64 - ty.bits());
            let (size, minus) = if signed { (v.unsigned_abs(), v < 0) } else { (b, false) };
            if size < 2 { return self.constant(Ty::Bool, 1) }
            let last = (0..64).take_while(|n| within(size, *n, most + (minus && n & 1 != 0) as u64)).count() as u64 - 1;
            let last = self.constant(Ty::U32, last);
            return self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::U32, a: n, b: last });
        }
        let args = vec![self.widest(ty, a), n, self.constant(Ty::U64, most), self.constant(Ty::Bool, signed as u64)];
        self.run(f::power_fits, args, Ty::Bool)
    }
    /// The 64 bits of a number.
    fn widest(&mut self, ty: Ty, a: Value) -> Value {
        let a = if ty.bits() == 64 { a } else { self.emit(Inst::Cast { from: ty, to: Ty::I64, a }) };
        if ty == Ty::U64 { a } else { self.emit(Inst::Cast { from: if ty.bits() == 64 { ty } else { Ty::I64 }, to: Ty::U64, a }) }
    }
    /// `a` to the power `n`, of which only the bits that fit are kept.
    fn power(&mut self, ty: Ty, (a, base): (Value, Option<u64>), (n, times): (Value, Option<u64>)) -> Value {
        if let Some(mut n) = times {
            let (mut base, mut all) = (a, None);
            while n > 0 {
                if n & 1 != 0 { all = Some(match all { Some(v) => self.plain(BinOp::Mul, ty, v, base), None => base }) }
                n /= 2;
                if n > 0 { base = self.plain(BinOp::Mul, ty, base, base) }
            }
            return all.unwrap_or_else(|| self.constant(ty, 1));
        }
        if base == Some(2) {
            let far = self.emit(Inst::Cast { from: Ty::U32, to: Ty::U64, a: n });
            let (one, zero, width) = (self.constant(Ty::U64, 1), self.constant(Ty::U64, 0), self.constant(Ty::U64, 64));
            let v = self.plain(BinOp::Shl, Ty::U64, one, far);
            let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: far, b: width });
            // Everything is shifted out from 64 on.
            let some = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: cond });
            let all = self.plain(BinOp::Sub, Ty::U64, zero, some);
            let v = self.plain(BinOp::And, Ty::U64, v, all);
            return if ty == Ty::U64 { v } else { self.emit(Inst::Cast { from: Ty::U64, to: ty, a: v }) };
        }
        let wide = self.widest(ty, a);
        let v = self.run(f::power, vec![wide, n], Ty::U64);
        if ty == Ty::U64 { v } else { self.emit(Inst::Cast { from: Ty::U64, to: ty, a: v }) }
    }
}
