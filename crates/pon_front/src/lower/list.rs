//! Vectors, slices and text: making them, their methods, and loops over them.
use super::*;
use crate::builtin::METHODS;
use crate::check::{By, Over};

/// A value on its way into a vector.
#[derive(Clone, Copy)]
pub(super) enum Item { Scalar(Held), Big(Gift) }

/// Where copies of a value go: into memory that belongs to nobody yet, to the end of this vector, or
/// each instead of an element that goes away.
enum Copies { Fresh, Added(Place), Instead }

impl Lower<'_, '_, '_> {
    // -------------------------------------------- Making them

    /// `Vec::new()` and the like.
    pub(super) fn make(&mut self, id: u32, n: Node, to: To) -> Value {
        let t = self.c.ty(id);
        let e = self.element_of(t);
        match n.op {
            make::NEW => { let p = self.target(to, t); self.empty(p); self.landed(p, t, to) }
            make::CAPACITY => {
                // For what has no bytes there is always room.
                let e = if self.tt.kind_of(&self.c.vars, self.tt.get(t).map_or(t, |d| d.elem)) & 8 != 0 { Layout { size: 0, ..e } } else { e };
                let (count, size) = (self.expr(n.a, To::Value), self.constant(Ty::Usize, e.size));
                let at = self.run(f::reserve, vec![count, size], Ty::Usize);
                let p = self.target(to, t);
                self.set_words(p, at, count, e);
                let zero = self.constant(Ty::Usize, 0);
                self.set_word(p, 2, zero);
                self.landed(p, t, to);
            }
            make::TEXT => return self.text_of(n.a, to),
            _ => {
                // The elements move from the array to the vector.
                let array = self.c.ty(n.a);
                let from = self.given(n.a, array, 0, false);
                let at = self.in_memory(from.at, array);
                let len = self.tt.get(array).map_or(0, |d| d.len);
                let (at, len, size) = (self.address(at), self.constant(Ty::Usize, len), self.constant(Ty::Usize, e.size));
                let new = self.run(f::copy_of, vec![at, len, size], Ty::Usize);
                let p = self.target(to, t);
                self.set_words(p, new, len, e);
                self.taken(from);
                self.landed(p, t, to);
            }
        }
        NO_VALUE
    }
    fn element_of(&self, t: Tv) -> Layout { self.tt.get(t).map_or(Layout { size: 0, align: 1, scalars: 0 }, |d| self.layout(d.elem)) }

    /// `vec![a, b]` or `vec![a; n]` at `p`.
    pub(super) fn build_vector(&mut self, n: Node, p: Place, t: Tv) {
        let Some(d) = self.tt.get(t) else { return };
        let (e, elem) = (self.layout(d.elem), self.c.vars.settle(d.elem));
        if n.kind == K::Repeat { return self.repeat_vector(n, p, elem) }
        if n.b == 0 { return self.empty(p) }
        let (count, size) = (self.constant(Ty::Usize, n.b as u64), self.constant(Ty::Usize, e.size));
        let at = self.run(f::reserve, vec![count, size], Ty::Usize);
        self.set_words(p, at, count, e);
        let p = self.stable(p, CF);
        // If an element leaves the function or loop, those before it are freed.
        let jumps = self.cleanup || (n.a..n.a + n.b).any(|i| self.flags(self.p.extra[i as usize]) & JUMP != 0);
        let mut flags = 0;
        for i in n.a..n.a + n.b { flags |= self.flags(self.p.extra[i as usize]) }
        // Until the vector is complete, each element is a separate part. A
        // jump drops them in reverse order before statement temporaries.
        if jumps {
            let zero = self.constant(Ty::Usize, 0);
            self.set_word(p, 2, zero);
            self.own_part(p, t);
        }
        let at = self.word(p, 0);
        let list = self.stable(Place::Val(at, 0), if jumps { flags | CF } else { flags });
        for i in 0..n.b {
            let part = Self::element(list, e, i as u64);
            self.expr_into(self.p.extra[(n.a + i) as usize], part, elem);
            if jumps { self.own_part(part, elem) }
        }
        if jumps {
            if self.tt.owns(&self.c.vars, elem) {
                for i in (0..n.b).rev() { self.disown(Self::element(list, e, i as u64)) }
            }
            let all = self.constant(Ty::Usize, n.b as u64);
            self.set_word(p, 2, all);
            self.disown(p);
        }
    }
    fn repeat_vector(&mut self, n: Node, p: Place, elem: Tv) {
        let (e, p) = (self.layout(elem), self.stable(p, CF));
        let zero = self.is_zero(n.a);
        let value = if is_single(elem) { Item::Scalar(self.hold(n.a, self.flags(n.b) | CF)) } else {
            let at = self.new_place(elem, false);
            self.expr_into(n.a, at, elem);
            self.own(at, elem);
            Item::Big(Gift { at, t: elem, forget: false, flight: false, moved_id: NONE })
        };
        let count = self.expr(n.b, To::Value);
        let size = self.constant(Ty::Usize, e.size);
        let at = self.run(f::reserve, vec![count, size], Ty::Usize);
        self.set_words(p, at, count, e);
        if e.scalars == 0 && self.copies(elem) { return }
        if zero || is_single(elem) && e.size == 1 {
            // All bytes are the same.
            let byte = match value {
                Item::Scalar(h) if !zero => { let a = self.take(h); self.emit(Inst::Cast { from: machine(elem), to: Ty::I32, a }) }
                _ => self.constant(Ty::I32, 0),
            };
            let size = self.plain(BinOp::Mul, Ty::Usize, count, size);
            self.emit(Inst::CallC { f: CFn::Memset, args: vec![at, byte, size] });
            return;
        }
        let v = self.view_at(p, self.vec_of(elem));
        let v = self.steady(v, CF);
        // The value may be among what is owned, but is not when it is used up.
        let base = self.drops.len();
        if self.cleanup { self.own_what(What::Buffer(p)) }
        let owned = self.drops.len() > base;
        self.put_copies(value, v.at, Held::Num(0), self.held(v.len), (e, elem), Copies::Fresh);
        if owned { self.drops.pop(); }
    }
    /// Put copies of a value in the elements `from..n` of a list. The last of them gets the value itself.
    fn put_copies(&mut self, value: Item, list: Place, from: Held, n: Held, (e, elem): (Layout, Tv), where_: Copies) {
        let full = matches!(where_, Copies::Instead);
        let whole = match value { Item::Big(g) if !self.copies(elem) => { self.disown(g.at); Some(g.at) } _ => None };
        self.each(from, n, |l, i| {
            let to = l.at_index(list, i, e);
            if full && whole.is_none() { l.drop_value(to, elem) }
            let Some(at) = whole else { return l.put_copy(value, to, elem) };
            let (more, last, done) = (l.label(), l.label(), l.label());
            let (a, one) = (l.emit(Inst::Get(i)), l.constant(Ty::Usize, 1));
            let (a, b) = (l.plain(BinOp::Add, Ty::Usize, a, one), l.take(n));
            let cond = l.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a, b });
            l.end(Term::Branch { cond, then: more, els: last });
            l.place_label(more);
            if full {
                if l.tt.custom(&l.c.vars, elem, Known::Clone) {
                    l.making(What::Value(at, elem), |l| { l.ask_trait(Known::Clone, "clone_from", elem, &[to, at], None); });
                } else {
                    // The old value goes away when the new one is there.
                    let new = l.new_place(elem, false);
                    l.making(What::Value(at, elem), |l| {
                        l.clone_value(at, new, elem);
                        l.making(What::CopyBack(new, to, elem), |l| l.drop_value(to, elem));
                    });
                    l.copy(new, to, elem);
                }
            } else if let Copies::Added(p) = where_ {
                l.making(What::Value(at, elem), |l| l.clone_value(at, to, elem));
                if l.cleanup { l.add_length(p, Held::Num(1)) }
            } else { l.making(What::Made(list, i, elem), |l| l.making(What::Value(at, elem), |l| l.clone_value(at, to, elem))) }
            l.jump(done);
            l.place_label(last);
            if full { l.making(What::CopyBack(at, to, elem), |l| l.drop_value(to, elem)) }
            l.copy(at, to, elem);
            if l.cleanup && let Copies::Added(p) = where_ { l.add_length(p, Held::Num(1)) }
            l.jump(done);
            l.place_label(done);
        });
        let Some(at) = whole.filter(|_| self.tt.owns(&self.c.vars, elem)) else { return };
        let (none, done) = (self.label(), self.label());
        let (a, b) = (self.take(from), self.take(n));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a, b });
        self.end(Term::Branch { cond, then: done, els: none });
        self.place_label(none);
        self.drop_value(at, elem);
        self.jump(done);
        self.place_label(done);
    }
    /// Any type with the same words as a vector.
    fn vec_of(&self, _: Tv) -> Tv { STRING }
    fn put_copy(&mut self, value: Item, to: Place, t: Tv) {
        match value {
            Item::Scalar(h) => { let v = self.take(h); self.store(to, machine(t), v) }
            Item::Big(g) => self.clone_value(g.at, to, t),
        }
    }

    /// A String with the text of anything that `{}` can write.
    fn text_of(&mut self, id: u32, to: To) -> Value {
        let t = self.ty(id);
        if self.is_text(t) {
            let v = self.view(id);
            let [at, len] = self.both(v);
            let size = self.constant(Ty::Usize, 1);
            let new = self.run(f::copy_of, vec![at, len, size], Ty::Usize);
            let p = self.target(to, STRING);
            self.set_words(p, new, len, self.layout(U8));
            self.landed(p, STRING, to);
            return NO_VALUE;
        }
        let what = self.shown(id, 0);
        self.new_string(to, |l, out| l.show(out, what, t, How::plain(false)))
    }
    /// A String that `write` appends to.
    fn new_string(&mut self, to: To, write: impl FnOnce(&mut Self, Place)) -> Value {
        let out = self.new_text();
        write(self, out);
        self.deliver(out, STRING, to, false)
    }

    /// `a + &b + &c`
    pub(super) fn concat(&mut self, id: u32, to: To) -> Value {
        let base = self.spine.len();
        let mut left = id;
        while self.p.nodes[left as usize].kind == K::Concat { self.spine.push(left); left = self.p.nodes[left as usize].a }
        // The right sides may leave the function or loop, with a value for the same place.
        let jumps = self.flags(id) & JUMP != 0;
        let p = if jumps { self.new_place(STRING, false) } else { self.target(to, STRING) };
        let p = self.stable(p, CF);
        self.expr_into(left, p, STRING);
        if jumps { self.own_part(p, STRING) }
        while self.spine.len() > base {
            let Some(m) = self.spine.pop() else { break };
            self.append_expr(p, self.p.nodes[m as usize].b);
        }
        if jumps { self.disown(p); return self.deliver(p, STRING, to, false) }
        self.landed(p, STRING, to);
        NO_VALUE
    }

    // -------------------------------------------- Growing

    /// Make sure that some more elements fit into the vector or String at `p`. Both
    /// outlast this block, which ends. `more` elements exist somewhere.
    fn ensure(&mut self, p: Place, more: Held, size: u64) { self.ensure_any(p, more, false, size) }
    /// `any`: they do not, so there may be no room for so many anywhere.
    fn ensure_any(&mut self, p: Place, more: Held, any: bool, size: u64) {
        let (len, cap) = (self.word(p, 2), self.word(p, 1));
        let cond = if let Held::Num(1) = more { self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: len, b: cap }) } else {
            let (free, more) = (self.plain(BinOp::Sub, Ty::Usize, cap, len), self.take(more));
            self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: free, b: more })
        };
        let (grow, fits) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: grow, els: fits });
        self.later(grow, Rest::Grow(p, more, any, size, fits));
        self.place_label(fits);
    }
    /// Append text, or the bytes of elements that own nothing.
    fn append_plain(&mut self, p: Place, v: View, e: Layout) {
        let v = self.steady(v, CF);
        let more = self.held(v.len);
        if e.size > 0 { self.ensure(p, more, e.size) }
        let len = self.word(p, 2);
        let list = self.word(p, 0);
        let to = self.scaled(Place::Val(list, 0), len, e);
        self.copy_elements(v.at, to, more, e);
        self.add_length(p, more);
    }
    /// Evaluate the operand before writing. When all we borrow is a scalar's
    /// temporary String, format it directly into the existing buffer.
    pub(super) fn append_expr(&mut self, p: Place, id: u32) {
        let arg = self.p.nodes[id as usize];
        if arg.kind == K::Ref && let call = self.p.nodes[arg.a as usize]
            && call.kind == K::Method && call.op == method::TO_STRING && is_single(self.ty(call.a)) {
            let what = self.shown(call.a, 0);
            let t = self.ty(call.a);
            if !matches!(p, Place::Locals(_)) { return self.show(p, what, t, How::plain(false)) }
            // The formatter takes the address of the String header.
            let out = self.new_slot(STRING);
            self.copy(p, out, STRING);
            self.show(out, what, t, How::plain(false));
            return self.copy(out, p, STRING);
        }
        let v = self.view(id);
        self.append(p, v)
    }
    pub(super) fn append(&mut self, p: Place, v: View) { self.append_plain(p, v, self.layout(U8)) }
    fn add_length(&mut self, p: Place, more: Held) {
        let (len, more) = (self.word(p, 2), self.take(more));
        let len = self.plain(BinOp::Add, Ty::Usize, len, more);
        self.set_word(p, 2, len);
    }
    fn copy_elements(&mut self, from: Place, to: Place, count: Held, e: Layout) {
        if e.size == 0 { return }
        let (to, from) = (self.address(to), self.address(from));
        if let Held::Num(n) = count && n <= 64 / e.size { self.emit(Inst::Copy { to, from, size: (n * e.size) as u32, align: 1 }); return }
        let size = self.bytes(count, e);
        if e.size == 1 { self.run(f::copy_bytes, vec![to, from, size], Ty::Unit); return }
        self.emit(Inst::CallC { f: CFn::Memcpy, args: vec![to, from, size] });
    }
    fn bytes(&mut self, count: Held, e: Layout) -> Value {
        if let Held::Num(n) = count { return self.constant(Ty::Usize, n * e.size) }
        let n = self.take(count);
        if e.size == 1 { return n }
        let size = self.constant(Ty::Usize, e.size);
        self.plain(BinOp::Mul, Ty::Usize, n, size)
    }

    /// A value that a vector takes, evaluated before what has the flags `later`.
    fn item(&mut self, id: u32, t: Tv, later: u8) -> Item {
        // It may be a copy of an element, which moves when the vector grows.
        let later = if self.tt.is_copy(&self.c.vars, t) { later | ASG } else { later };
        if is_single(t) { Item::Scalar(self.hold(id, later)) } else { Item::Big(self.given(id, t, later, false)) }
    }
    /// Put an item where it stays.
    fn put_item(&mut self, item: Item, to: Place, t: Tv) {
        match item {
            Item::Scalar(h) => { let v = self.take(h); self.store(to, machine(t), v) }
            Item::Big(g) => { self.copy(g.at, to, t); self.taken(g) }
        }
    }
    /// A usize for use in several blocks.
    pub(super) fn number(&mut self, id: u32, later: u8) -> Held {
        match known_index(self.p.nodes[id as usize]) {
            Some(n) => Held::Num(n),
            None if self.p.nodes[id as usize].kind == K::Path && later & ASG == 0 && matches!(self.place(id, false), Place::Locals(_)) => Held::Later(id),
            None => { let v = self.expr(id, To::Value); self.keep_as(v, Ty::Usize) }
        }
    }
    /// Go on only if `cond` holds, else panic with what `f` makes of the arguments.
    fn check(&mut self, cond: Value, f: SymId, args: Vec<Held>, pos: Pos) {
        let (ok, bad) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: ok, els: bad });
        self.later(bad, Rest::Message(f, args, pos));
        self.place_label(ok);
    }
    /// The same with a fixed message.
    pub(super) fn check_text(&mut self, cond: Value, message: &str, pos: Pos) {
        let (ok, bad) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: ok, els: bad });
        self.p.strs.push(message.into());
        self.later(bad, Rest::Panic(self.p.strs.len() as u32 - 1, pos));
        self.place_label(ok);
    }
    pub(super) fn compare_words(&mut self, op: CmpOp, a: Held, b: Held) -> Value {
        let (a, b) = (self.take(a), self.take(b));
        self.emit(Inst::Cmp { op, ty: Ty::Usize, a, b })
    }

    // -------------------------------------------- Parts

    /// `v[a..b]`
    pub(super) fn cut(&mut self, n: Node) -> View {
        let t = self.ty(n.a);
        let v = self.view(n.a);
        if n.b == NONE && n.c == NONE { return v }
        let v = self.steady(v, [n.b, n.c].iter().fold(CF, |all, &i| if i == NONE { all } else { all | self.flags(i) }));
        let from = if n.b == NONE { Held::Num(0) } else { self.number(n.b, if n.c == NONE { 0 } else { self.flags(n.c) }) };
        let len = self.held(v.len);
        let to = if n.c == NONE { len } else { self.number(n.c, 0) };
        let (closed, pos) = (n.op == range::CLOSED, self.pos(self.p.name_place(self.p.bracket(n), n.end)));
        let flag = |l: &mut Self, b: bool| { let v = l.constant(Ty::Bool, b as u64); l.keep_as(v, Ty::Bool) };
        if self.is_text(t) {
            let [at, count] = self.both(v);
            let mut args = vec![at, count, self.take(from), self.take(to)];
            args.push(self.constant(Ty::Bool, closed as u64));
            let bad = self.run(f::bad_cut, args, Ty::Bool);
            let cond = self.emit(Inst::Not { ty: Ty::Bool, a: bad });
            let at = self.address(v.at);
            let at = if let Place::Ptr(l, 0) = v.at { Held::Local(l) } else { self.keep_as(at, Ty::Usize) };
            let closed = flag(self, closed);
            self.check(cond, f::cut_message, vec![at, len, from, to, closed], pos);
        } else {
            let cond = if n.c == NONE { self.compare_words(CmpOp::Le, from, len) } else {
                let end = self.compare_words(if closed { CmpOp::Lt } else { CmpOp::Le }, to, len);
                if n.b == NONE { end } else {
                    let (a, b) = (self.take(from), self.end_of(to, closed));
                    let start = self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::Usize, a, b });
                    self.plain(BinOp::And, Ty::Bool, end, start)
                }
            };
            let closed = flag(self, closed);
            self.check(cond, f::range_message, vec![from, to, len, closed], pos);
        }
        let end = self.end_of(to, closed);
        let start = self.take(from);
        let count = self.plain(BinOp::Sub, Ty::Usize, end, start);
        let at = if let Held::Num(0) = from { v.at } else { let e = if self.is_text(t) { self.layout(U8) } else { self.element_of(t) }; self.scaled(v.at, start, e) };
        View { at, len: Length::Val(count) }
    }
    pub(super) fn end_of(&mut self, to: Held, closed: bool) -> Value {
        let to = self.take(to);
        if !closed { return to }
        let one = self.constant(Ty::Usize, 1);
        self.plain(BinOp::Add, Ty::Usize, to, one)
    }
    /// A method that gives a part of its receiver.
    pub(super) fn part_by_method(&mut self, n: Node) -> View {
        let v = self.view(n.a);
        let mut at = v.at;
        let mut len = v.len;
        if matches!(n.op, method::TRIM | method::TRIM_START) {
            let [p, m] = self.both(v);
            let skip = self.run(f::trim_start, vec![p, m], Ty::Usize);
            at = Place::Val(self.plain(BinOp::Add, Ty::Usize, p, skip), 0);
            len = Length::Val(self.plain(BinOp::Sub, Ty::Usize, m, skip));
        }
        if matches!(n.op, method::TRIM | method::TRIM_END) {
            let args = self.both(View { at, len }).to_vec();
            len = Length::Val(self.run(f::trim_end, args, Ty::Usize));
        }
        View { at, len }
    }

    // -------------------------------------------- Methods

    pub(super) fn builtin(&mut self, id: u32, n: Node, to: To) -> Value {
        let m = &METHODS[n.op as usize];
        let t = self.ty(n.a);
        let args: [u32; 2] = std::array::from_fn(|i| if (i as u32) < n.c { self.p.extra[n.b as usize + i] } else { NONE });
        let flags = args.map(|a| if a == NONE { 0 } else { self.flags(a) });
        // A panic is reported where the name of the method stands.
        let at = self.name_site(n);
        match n.op {
            method::AS_STR | method::AS_SLICE if matches!(to, To::Nowhere) => { self.view(n.a); NO_VALUE }
            _ if self.tt.is_compound(t) && n.op != method::CLONE => return self.holder_method(id, n, to),
            _ if Self::gives_holder(n.op) => return self.search(id, n, to),
            method::CHECKED_ADD..=method::MAX => return self.int_method(id, n, to),
            method::COUNT_CHARS => {
                let v = self.view(n.a);
                let args = self.both(v).to_vec();
                let v = self.run(f::count_chars, args, Ty::Usize);
                self.finish(v, to)
            }
            method::LEN | method::IS_EMPTY => {
                let len = if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) {
                    if self.is_place(n.a) { self.place(n.a, false); } else { self.expr(n.a, To::Nowhere); }
                    self.constant(Ty::Usize, d.len)
                } else {
                    let v = self.view(n.a);
                    self.length(v.len)
                };
                if n.op == method::LEN { return self.finish(len, to) }
                let zero = self.constant(Ty::Usize, 0);
                let v = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: len, b: zero });
                self.finish(v, to)
            }
            method::CLONE => {
                // One that is written in the program may do anything, and a list has no more room than it needs afterwards.
                let written = self.tt.custom(&self.c.vars, t, Known::Clone);
                if t < STRUCT || !written && !self.is_place(n.a) && !self.tt.is_ref(self.c.ty(n.a)) && !self.tt.shows_room(&self.c.vars, t) { return self.expr(n.a, to) }
                let from = self.place(n.a, false);
                if matches!(to, To::Nowhere) && !written { return NO_VALUE }
                if self.copies(t) { return self.deliver(from, t, to, false) }
                let from = self.stable(from, CF);
                let p = self.target(to, t);
                let p = self.stable(p, CF);
                let prev_clone = self.clone_pos;
                if self.has_own(t, Known::Clone) { self.clone_pos = Some(self.pos(at)); }
                self.clone_value(from, p, t);
                self.clone_pos = prev_clone;
                self.landed(p, t, to);
                NO_VALUE
            }
            method::TO_STRING | method::TO_OWNED => self.text_of(n.a, to),
            method::TO_VEC => {
                let v = self.view(n.a);
                let result = self.c.ty(id);
                let p = self.target(to, result);
                let p = self.stable(p, CF);
                self.clone_list(v, p, self.elem(t));
                self.landed(p, result, to);
                NO_VALUE
            }
            _ if m.on & (method::VEC | method::STRING) != 0 && m.takes == method::Takes::Change => {
                let p = self.place(n.a, false);
                let p = self.stable(p, CF | flags[0] | flags[1]);
                if t == STRING { self.change_text(n.op, p, args, flags, at) } else { return self.change_vector(n.op, (p, t), args, flags, at, to) }
                self.finish(NO_VALUE, unit(to))
            }
            _ if m.on & method::SLICE != 0 => {
                let v = self.view(n.a);
                let v = self.steady(v, flags[0] | flags[1] | CF);
                let v = self.slice_method(n.op, v, self.elem(t), args, flags, at, to);
                if m.gives == method::Gives::String { v } else { self.finish(v, if v == NO_VALUE { unit(to) } else { to }) }
            }
            _ if m.on & method::TEXT != 0 => self.text_method(n, args, flags, to),
            method::LEN_UTF8 => {
                let c = self.expr(n.a, To::Value);
                let v = self.run(f::char_len, vec![c], Ty::Usize);
                self.finish(v, to)
            }
            _ => {
                let c = self.expr(n.a, To::Value);
                let ty = machine(t);
                let wide = if ty == Ty::U32 { c } else { self.emit(Inst::Cast { from: ty, to: Ty::U32, a: c }) };
                let v = match n.op {
                    method::TO_UPPER | method::TO_LOWER => {
                        let v = self.run(if n.op == method::TO_UPPER { f::to_upper } else { f::to_lower }, vec![wide], Ty::U32);
                        if ty == Ty::U32 { v } else { self.emit(Inst::Cast { from: Ty::U32, to: ty, a: v }) }
                    }
                    // The rest ask what the character is, in the order of the library.
                    op => self.run(SymId(f::is_ascii.0 + (op - method::IS_ASCII) as u32), vec![wide], Ty::Bool),
                };
                self.finish(v, to)
            }
        }
    }
    pub(super) fn elem(&self, t: Tv) -> Tv { self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem)) }

    /// A method that changes the vector at `p`.
    fn change_vector(&mut self, op: u8, (p, t): (Place, Tv), args: [u32; 2], flags: [u8; 2], at: u32, to: To) -> Value {
        let elem = self.elem(t);
        let e = self.layout(elem);
        let zero = Held::Num(0);
        match op {
            method::PUSH => {
                let item = self.item(args[0], elem, CF);
                if e.size > 0 { self.ensure(p, Held::Num(1), e.size) }
                let end = self.end_place(p, e);
                self.put_item(item, end, elem);
                self.add_length(p, Held::Num(1));
            }
            method::CLEAR => {
                self.drop_all(p, zero, elem);
            }
            method::TRUNCATE => { let n = self.number(args[0], 0); self.truncate(p, n, elem) }
            method::RESIZE => {
                let n = self.number(args[0], flags[1]);
                let value = if is_single(elem) { Item::Scalar(self.hold(args[1], CF)) } else {
                    let at = self.new_place(elem, false);
                    self.expr_into(args[1], at, elem);
                    self.own(at, elem);
                    Item::Big(Gift { at, t: elem, forget: false, flight: false, moved_id: NONE })
                };
                self.truncate(p, n, elem);
                // Now it is no longer than that.
                let (a, b) = (self.take(n), self.word(p, 2));
                let more = self.plain(BinOp::Sub, Ty::Usize, a, b);
                let more = self.keep_as(more, Ty::Usize);
                if e.size > 0 || !self.copies(elem) {
                    if e.size > 0 { self.ensure_any(p, more, true, e.size) }
                    let from = self.word(p, 2);
                    let from = self.keep_as(from, Ty::Usize);
                    let list = self.contents(p, CF);
                    self.put_copies(value, list, from, n, (e, elem), Copies::Added(p));
                    if self.cleanup && !self.copies(elem) { return self.finish(NO_VALUE, unit(to)) }
                }
                self.add_length(p, more);
            }
            method::INSERT => {
                let i = self.number(args[0], flags[1]);
                let item = self.item(args[1], elem, CF);
                let len = self.kept_length(p);
                let cond = self.compare_words(CmpOp::Le, i, len);
                self.index_check(cond, "insertion", i, "<=", len, self.pos(at));
                if e.size > 0 { self.ensure(p, Held::Num(1), e.size) }
                let list = self.contents(p, 0);
                let gap = self.index_place(list, i, e);
                self.shift(gap, Self::part(gap, e.size as u32, 0), i, len, e);
                self.put_item(item, gap, elem);
                self.add_length(p, Held::Num(1));
            }
            method::REMOVE | method::SWAP_REMOVE => {
                let i = self.number(args[0], 0);
                let len = self.kept_length(p);
                let cond = self.compare_words(CmpOp::Lt, i, len);
                let pos = if op == method::REMOVE { self.pos(at) } else { Pos::LIBRARY };
                self.index_check(cond, if op == method::REMOVE { "removal" } else { "swap_remove" }, i, "<", len, pos);
                let list = self.contents(p, 0);
                let from = self.index_place(list, i, e);
                let (mut v, mut result) = (NO_VALUE, Place::Zero);
                if is_single(elem) { v = self.load(from, machine(elem)) } else if !matches!(to, To::Nowhere) || self.tt.owns(&self.c.vars, elem) {
                    result = self.target(to, elem);
                    self.copy(from, result, elem);
                }
                let (n, one) = (self.take(len), self.constant(Ty::Usize, 1));
                let last = self.plain(BinOp::Sub, Ty::Usize, n, one);
                if op == method::REMOVE {
                    let i = self.take(i);
                    let count = self.plain(BinOp::Sub, Ty::Usize, last, i);
                    self.move_elements(Self::part(from, e.size as u32, 0), from, count, e);
                } else {
                    let end = self.scaled(list, last, e);
                    self.copy(end, from, elem);
                }
                self.set_word(p, 2, last);
                if is_single(elem) { return self.finish(v, to) }
                if !matches!(to, To::Nowhere) || result != Place::Zero { self.landed(result, elem, to) }
                return NO_VALUE;
            }
            method::APPEND => {
                let q = self.place(args[0], false);
                let q = self.stable(q, CF);
                let v = self.view_at(q, t);
                self.append_plain(p, v, e);
                let none = self.take(zero);
                self.set_word(q, 2, none);
            }
            _ => {
                let v = self.view(args[0]);
                if self.copies(elem) { self.append_plain(p, v, e); return self.finish(NO_VALUE, unit(to)) }
                let v = self.steady(v, CF);
                let more = self.held(v.len);
                if e.size > 0 { self.ensure(p, more, e.size) }
                let end = self.end_place(p, e);
                let end = self.stable(end, CF);
                self.each(zero, more, |l, i| {
                    let (from, to) = (l.at_index(v.at, i, e), l.at_index(end, i, e));
                    l.clone_value(from, to, elem);
                    if l.cleanup { l.add_length(p, Held::Num(1)) }
                });
                if !self.cleanup { self.add_length(p, more) }
            }
        }
        self.finish(NO_VALUE, unit(to))
    }
    pub(super) fn index_place(&mut self, list: Place, i: Held, e: Layout) -> Place {
        let i = self.take(i);
        self.scaled(list, i, e)
    }
    /// The memory of a vector or String.
    pub(super) fn contents(&mut self, p: Place, later: u8) -> Place {
        let at = self.word(p, 0);
        self.stable(Place::Val(at, 0), later)
    }
    /// The place after its last element.
    fn end_place(&mut self, p: Place, e: Layout) -> Place {
        let (list, len) = (self.contents(p, 0), self.word(p, 2));
        self.scaled(list, len, e)
    }
    fn kept_length(&mut self, p: Place) -> Held {
        let len = self.word(p, 2);
        self.keep_as(len, Ty::Usize)
    }
    fn index_check(&mut self, cond: Value, what: &'static str, i: Held, than: &'static str, len: Held, pos: Pos) {
        let (ok, bad) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: ok, els: bad });
        self.later(bad, Rest::Index(Box::new((what, i, than, len)), pos));
        self.place_label(ok);
    }
    /// Move the elements from one index to the end, which may overlap with where they go.
    fn shift(&mut self, from: Place, to: Place, i: Held, len: Held, e: Layout) {
        let (n, i) = (self.take(len), self.take(i));
        let count = self.plain(BinOp::Sub, Ty::Usize, n, i);
        self.move_elements(from, to, count, e);
    }
    fn move_elements(&mut self, from: Place, to: Place, count: Value, e: Layout) {
        if e.size == 0 { return }
        let size = self.bytes(Held::Now(count), e);
        let (to, from) = (self.address(to), self.address(from));
        self.emit(Inst::CallC { f: CFn::Memmove, args: vec![to, from, size] });
    }
    /// Free the elements from an index on. As in Rust, they no longer belong to the vector when
    /// the first of them goes away.
    fn drop_all(&mut self, p: Place, from: Held, elem: Tv) {
        let first = self.cleanup;
        let shorten = |l: &mut Self| { let n = l.take(from); l.set_word(p, 2, n) };
        if self.tt.owns(&self.c.vars, elem) {
            let (list, len) = (self.contents(p, CF), self.kept_length(p));
            if first { shorten(self) }
            self.drop_elements(list, from, len, elem);
            if first { return }
        }
        shorten(self)
    }
    /// Leave no more than `n` elements.
    fn truncate(&mut self, p: Place, n: Held, elem: Tv) {
        let len = self.kept_length(p);
        let cond = self.compare_words(CmpOp::Lt, n, len);
        let (less, done) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: less, els: done });
        self.place_label(less);
        self.drop_all(p, n, elem);
        self.jump(done);
        self.place_label(done);
    }

    /// A method that changes the String at `p`.
    fn change_text(&mut self, op: u8, p: Place, args: [u32; 2], flags: [u8; 2], at: u32) {
        let pos = self.pos(at);
        match op {
            method::CLEAR => { let none = self.constant(Ty::Usize, 0); self.set_word(p, 2, none) }
            method::PUSH_STR => self.append_expr(p, args[0]),
            method::PUSH_CHAR => {
                if self.p.nodes[args[0] as usize].kind == K::Char { let v = self.pattern(args[0]); return self.append(p, v) }
                let c = self.hold(args[0], CF);
                self.ensure(p, Held::Num(4), 1);
                let end = self.end_place(p, self.layout(U8));
                let args = vec![self.take(c), self.address(end)];
                let n = self.run(f::encode, args, Ty::Usize);
                self.add_length(p, Held::Now(n));
            }
            method::CUT => {
                let n = self.number(args[0], 0);
                let len = self.kept_length(p);
                // Beyond the end there is nothing to do.
                let (less, done) = (self.label(), self.label());
                let cond = self.compare_words(CmpOp::Le, n, len);
                self.end(Term::Branch { cond, then: less, els: done });
                self.place_label(less);
                self.boundary(p, len, n, "assertion failed: self.is_char_boundary(new_len)", pos);
                let n = self.take(n);
                self.set_word(p, 2, n);
                self.jump(done);
                self.place_label(done);
            }
            _ => {
                let i = self.number(args[0], flags[1]);
                let v = if op == method::INSERT_STR { self.view(args[1]) } else {
                    let c = self.expr(args[1], To::Value);
                    let (at, n) = self.encoded(c);
                    View { at: Place::Val(at, 0), len: Length::Val(n) }
                };
                let v = self.steady(v, CF);
                let len = self.kept_length(p);
                self.boundary(p, len, i, "assertion failed: self.is_char_boundary(idx)", pos);
                let (more, e) = (self.held(v.len), self.layout(U8));
                self.ensure(p, more, 1);
                let list = self.contents(p, 0);
                let gap = self.index_place(list, i, e);
                let after = self.index_place(gap, more, e);
                self.shift(gap, after, i, len, e);
                self.copy_elements(v.at, gap, more, e);
                self.add_length(p, more);
            }
        }
    }
    fn boundary(&mut self, p: Place, len: Held, i: Held, message: &str, pos: Pos) {
        let args = vec![self.word(p, 0), self.take(len), self.take(i)];
        let bad = self.run(f::splits_char, args, Ty::Bool);
        let cond = self.emit(Inst::Not { ty: Ty::Bool, a: bad });
        self.check_text(cond, message, pos);
    }

    /// A method of slices, given a view that outlasts this block. Returns the scalar that
    /// it gives.
    fn slice_method(&mut self, op: u8, v: View, elem: Tv, args: [u32; 2], flags: [u8; 2], at: u32, to: To) -> Value {
        let e = self.layout(elem);
        let len = self.held(v.len);
        match op {
            method::SWAP => {
                let (i, j) = (self.number(args[0], flags[1]), self.number(args[1], 0));
                let pos = self.pos(at);
                for i in [i, j] { let (index, len) = (self.take(i), self.take(len)); self.emit(Inst::Bounds { index, len, pos }); }
                let (a, b) = (self.index_place(v.at, i, e), self.index_place(v.at, j, e));
                self.swap(a, b, elem);
                NO_VALUE
            }
            method::REVERSE => {
                let (n, two) = (self.take(len), self.constant(Ty::Usize, 2));
                let half = self.plain(BinOp::Div, Ty::Usize, n, two);
                let half = self.keep_as(half, Ty::Usize);
                self.each(Held::Num(0), half, |l, i| {
                    let a = l.index_place(v.at, Held::Local(i), e);
                    let (n, i, one) = (l.take(len), l.emit(Inst::Get(i)), l.constant(Ty::Usize, 1));
                    let j = l.plain(BinOp::Sub, Ty::Usize, n, i);
                    let j = l.plain(BinOp::Sub, Ty::Usize, j, one);
                    let b = l.scaled(v.at, j, e);
                    l.swap(a, b, elem);
                });
                NO_VALUE
            }
            method::SORT | method::SORT_UNSTABLE => {
                let mut list = self.both(v).to_vec();
                if elem >= STRUCT { list.push(self.constant(Ty::Usize, e.size)) }
                let callee = if elem == I128 { f::sort_i128 } else if elem == U128 { f::sort_u128 } else if elem >= STRUCT { f::sort_texts } else { crate::library::sort(machine(elem)) };
                self.run(callee, list, Ty::Unit);
                NO_VALUE
            }
            method::FILL => {
                let value = if is_single(elem) { Item::Scalar(self.hold(args[0], CF)) } else {
                    let at = self.new_place(elem, false);
                    self.expr_into(args[0], at, elem);
                    self.own(at, elem);
                    Item::Big(Gift { at, t: elem, forget: false, flight: false, moved_id: NONE })
                };
                if e.size == 0 && self.copies(elem) { return NO_VALUE }
                self.put_copies(value, v.at, Held::Num(0), len, (e, elem), Copies::Instead);
                NO_VALUE
            }
            method::COPY_FROM => {
                let from = self.view(args[0]);
                let from = self.steady(from, CF);
                let n = self.held(from.len);
                let cond = self.compare_words(CmpOp::Eq, n, len);
                let pos = self.pos(at);
                self.check(cond, f::lengths_message, vec![n, len], pos);
                self.copy_elements(from.at, v.at, len, e);
                NO_VALUE
            }
            method::HAS => {
                let x = self.sought(args[0], elem);
                // Leaving the loop early means that it is there.
                let absent = self.joined(|l, found| l.each(Held::Num(0), len, |l, i| {
                    let p = l.at_index(v.at, i, e);
                    let differ = l.label();
                    match x {
                        Item::Scalar(_) if elem == UNIT => {}
                        Item::Scalar(h) => {
                            let (a, b) = (l.load(p, machine(elem)), l.take(h));
                            let cond = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: machine(elem), a, b });
                            l.or_else(cond, differ);
                        }
                        Item::Big(g) => l.compare(p, g.at, (elem, elem), differ, false),
                    }
                    l.jump(found);
                    l.place_label(differ);
                }));
                self.emit(Inst::Not { ty: Ty::Bool, a: absent })
            }
            method::BEGINS | method::ENDS => {
                let t = self.ty(args[0]);
                let part = self.view(args[0]);
                let part = self.steady(part, CF);
                let n = self.held(part.len);
                let (this, other) = (elem, self.elem(t));
                self.joined(|l, no| {
                    let cond = l.compare_words(CmpOp::Le, n, len);
                    l.or_else(cond, no);
                    let mut from = v.at;
                    if op == method::ENDS {
                        let (all, n) = (l.take(len), l.take(n));
                        let skip = l.plain(BinOp::Sub, Ty::Usize, all, n);
                        from = l.scaled(v.at, skip, e);
                        from = l.stable(from, CF);
                    }
                    l.compare_elements(part, other, from, this, no);
                })
            }
            _ => {
                // concat and join
                let between = if op == method::JOIN { self.view(args[0]) } else { View { at: Place::Zero, len: Length::Known(0) } };
                self.new_string(to, |l, out| {
                    let mut list = vec![l.address(out)];
                    list.extend(l.both(v));
                    list.push(l.constant(Ty::Usize, e.size));
                    list.extend(l.both(between));
                    l.run(f::join, list, Ty::Unit);
                })
            }
        }
    }
    /// An element that a reference leads to, for use in several blocks.
    pub(super) fn sought(&mut self, id: u32, elem: Tv) -> Item {
        if is_single(elem) {
            let v = self.expr(id, To::Value);
            return Item::Scalar(if elem == UNIT { Held::Now(v) } else { self.keep_as(v, machine(elem)) });
        }
        let p = self.place(id, false);
        Item::Big(Gift { at: self.stable(p, CF), t: elem, forget: false, flight: false, moved_id: NONE })
    }
    /// Exchange two values of the same type, which may be at the same place.
    fn swap(&mut self, a: Place, b: Place, t: Tv) {
        let l = self.layout(t);
        if l.scalars > SHORT || self.is_mixed(t) {
            let temp = self.new_slot(t);
            self.copy(a, temp, t);
            self.copy(b, a, t);
            return self.copy(temp, b, t);
        }
        let list = self.scalars(t);
        let mut loaded = vec![];
        for p in [a, b] { for &(ty, off) in &list { loaded.push(self.load(Self::part(p, off, 0), ty)) } }
        for (k, p) in [b, a].into_iter().enumerate() {
            for (i, &(ty, off)) in list.iter().enumerate() { self.store(Self::part(p, off, 0), ty, loaded[k * list.len() + i]) }
        }
    }

    /// Text to look for: a `&str` or char.
    pub(super) fn pattern(&mut self, id: u32) -> View {
        if self.ty(id) != CHAR { return self.view(id) }
        let n = self.p.nodes[id as usize];
        if n.kind == K::Char && n.a != 0 && let Some(c) = char::from_u32(n.a) {
            self.p.strs.push(c.into());
            return View { at: Place::Val(self.emit(Inst::StrAddr(self.p.strs.len() as u32 - 1)), 0), len: Length::Known(c.len_utf8() as u64) };
        }
        let c = self.expr(id, To::Value);
        let (at, len) = self.encoded(c);
        View { at: Place::Val(at, 0), len: Length::Val(len) }
    }

    /// The offset of the first `p` in `v` from an offset on, or the largest number. `byte`: that is all of `p`.
    pub(super) fn find(&mut self, v: View, p: View, byte: Option<u8>, from: Value) -> Value {
        let mut args = self.both(v).to_vec();
        match byte { Some(b) => args.push(self.constant(Ty::U8, b as u64)), None => args.extend(self.both(p)) }
        args.push(from);
        self.run(if byte.is_some() { f::find_byte } else { f::find }, args, Ty::Usize)
    }

    /// A method that only looks at a text.
    fn text_method(&mut self, n: Node, args: [u32; 2], flags: [u8; 2], to: To) -> Value {
        // Only a statement, since `reference` has seen to all others.
        if matches!(METHODS[n.op as usize].gives, method::Gives::Text) { self.part_by_method(n); return NO_VALUE }
        let v = self.view(n.a);
        let v = self.steady(v, flags[0] | flags[1]);
        match n.op {
            method::CONTAINS | method::STARTS_WITH | method::ENDS_WITH => {
                let p = self.pattern(args[0]);
                let v = if n.op != method::CONTAINS { self.matches(v, p, Some(n.op)) } else {
                    let from = self.constant(Ty::Usize, 0);
                    let a = self.find(v, p, self.single_byte(p), from);
                    let b = self.length(v.len);
                    self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::Usize, a, b })
                };
                self.finish(v, to)
            }
            method::REPEAT => {
                let count = self.expr(args[0], To::Value);
                self.new_string(to, |l, out| {
                    let mut list = vec![l.address(out)];
                    list.extend(l.both(v));
                    list.push(count);
                    l.run(f::repeat, list, Ty::Unit);
                })
            }
            method::REPLACE => {
                let p = self.pattern(args[0]);
                let p = self.steady(p, flags[1]);
                let with = self.view(args[1]);
                self.new_string(to, |l, out| {
                    let mut list = vec![l.address(out)];
                    for v in [v, p, with] { list.extend(l.both(v)) }
                    l.run(f::replace, list, Ty::Unit);
                })
            }
            _ => self.new_string(to, |l, out| {
                let mut list = vec![l.address(out)];
                list.extend(l.both(v));
                l.run(if n.op == method::TEXT_UPPER { f::upper_text } else { f::lower_text }, list, Ty::Unit);
            }),
        }
    }

    // -------------------------------------------- Operations of the library

    pub(super) fn raw(&mut self, id: u32, n: Node, to: To) -> Value {
        if n.op == special::PTR_EQ {
            let address = |l: &mut Self, i: u32| {
                let arg = l.p.extra[(n.b + i) as usize];
                if l.tt.is_ref(l.c.ty(arg)) {
                    let p = l.place(arg, true);
                    l.address(p)
                } else {
                    let p = l.place(arg, false);
                    l.word(p, 0)
                }
            };
            let a = address(self, 0);
            let first = self.keep_as(a, Ty::Usize);
            let b = address(self, 1);
            let a = self.take(first);
            let equal = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a, b });
            return self.finish(equal, to)
        }
        if matches!(n.op, special::PTR_CAST | special::PTR_REF) {
            self.raw_access |= n.op == special::PTR_REF;
            let a = self.p.extra[n.b as usize];
            let from = self.c.ty(a);
            let at = if self.tt.is_ref(from) {
                let place = self.place(a, true);
                self.address(place)
            } else if from == USIZE {
                self.expr(a, To::Value)
            } else {
                let place = self.place(a, false);
                self.word(place, 0)
            };
            let ty = self.c.ty(id);
            if ty == USIZE { return self.finish(at, to) }
            let p = self.new_place(ty, false);
            self.set_word(p, 0, at);
            return self.hand(p, ty, to, true)
        }
        if !(special::ATOMIC..special::ATOMIC + special::ATOMICS.len() as u8).contains(&n.op) && n.op >= special::SURE_ROOM { return self.own_raw(id, n, to) }
        let mut args = Vec::with_capacity(n.c as usize);
        let mut later = 0;
        for i in (0..n.c).rev() {
            args.push(later);
            later |= self.flags(self.p.extra[(n.b + i) as usize]);
        }
        let mut held = vec![];
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            // A text is a literal.
            held.push(if self.c.ty(a) == REF_STR { Held::Num(self.p.nodes[a as usize].a as u64) } else { self.hold(a, args[(n.c - 1 - i) as usize]) });
        }
        if n.op >= special::ATOMIC {
            let op = special::ATOMICS[(n.op - special::ATOMIC) as usize].1;
            let ty = crate::types::machine(n.a);
            let args = held.into_iter().map(|h| self.take(h)).collect();
            let v = self.emit(Inst::Atomic { op, ty, args });
            return if op.ret(ty) == Ty::Unit { self.finish(NO_VALUE, unit(to)) } else { self.finish(v, to) }
        }
        let text = |l: &mut Self, i: usize| {
            let s = match held[i] { Held::Num(s) => s as u32, _ => 0 };
            let len = l.p.strs[s as usize].len() as u64;
            [l.emit(Inst::StrAddr(s)), l.constant(Ty::Usize, len)]
        };
        let v = match RAW[n.a as usize].what {
            Do::Load(ty) => { let addr = self.take(held[0]); self.emit(Inst::Load { ty, addr, off: 0 }) }
            Do::Store(ty) => {
                let (addr, a) = (self.take(held[0]), self.take(held[1]));
                self.emit(Inst::Store { ty, addr, off: 0, a });
                NO_VALUE
            }
            Do::C(f) => {
                let args = held.into_iter().map(|h| self.take(h)).collect();
                let v = self.emit(Inst::CallC { f, args });
                if f.sig().1 == Ty::Unit { NO_VALUE } else { v }
            }
            Do::Say => {
                let mut args = vec![self.take(held[0])];
                args.extend(text(self, 1));
                self.run(f::put, args, Ty::Unit);
                NO_VALUE
            }
            Do::Stop => {
                let [addr, len] = text(self, 0);
                self.emit(Inst::PanicBytes { addr, len, pos: Pos::LIBRARY });
                self.end(Term::Unreachable);
                return NO_VALUE;
            }
            Do::Table(i) => {
                self.p.strs.push(TABLES.lines().nth(i).unwrap_or("").into());
                self.emit(Inst::StrAddr(self.p.strs.len() as u32 - 1))
            }
            Do::Format(ty, debug) => {
                let (a, buf) = (self.take(held[0]), self.take(held[1]));
                self.emit(Inst::Format { ty, a, debug, buf })
            }
            Do::Fixed(digits) => {
                let (a, buf) = (self.take(held[0]), self.take(held[1]));
                self.emit(Inst::FormatFixed { a, digits, buf })
            }
            Do::Bit(op, ty) => {
                let a = self.take(held[0]);
                self.emit(Inst::Bit { op, ty, a })
            }
            Do::Rotate(left, ty) => {
                let (a, b) = (self.take(held[0]), self.take(held[1]));
                self.emit(Inst::Rotate { left, ty, a, b })
            }
            Do::MulHi(ty) => {
                let (a, b) = (self.take(held[0]), self.take(held[1]));
                self.emit(Inst::MulHi { ty, a, b })
            }
            Do::Fma(ty) => {
                let (a, b, c) = (self.take(held[0]), self.take(held[1]), self.take(held[2]));
                self.emit(Inst::Fma { ty, a, b, c })
            }
        };
        self.finish(v, if v == NO_VALUE { unit(to) } else { to })
    }

    // -------------------------------------------- Loops

    /// `for` over anything but a plain range.
    pub(super) fn for_head(&mut self, n: Node, decl: Option<u32>) {
        let at = n.a as usize;
        let h = self.c.heads[self.p.extra[at + 3] as usize];
        let first = (self.p.extra[at + 4] != NONE && self.p.extra[at + 7] & FIRST_WILD == 0).then(|| self.p.extra[at + 6]);
        let (first, by_copy) = (first.map(|d| (d, self.variable(d))), self.p.extra[at + 7] & BY_COPY != 0);
        match h.over {
            Over::Range => self.for_steps(n, h, decl, first),
            Over::Elements(By::Value) if self.tt.kind(self.c.ty(h.of)) == Some(Kind::Vec) || !self.tt.is_copy(&self.c.vars, self.c.ty(h.of)) => self.for_taken(n, h, decl, first, by_copy),
            Over::Elements(by) => self.for_elements(n, h, decl, first, by == By::Value || by_copy),
            Over::Bytes => self.for_elements(n, h, decl, first, true),
            _ => self.for_text(n, h, decl, first),
        }
    }
    /// Give a variable its place. What is before the body of an arm may be there several times;
    /// then this is the same every time.
    pub(super) fn variable(&mut self, d: u32) -> Place {
        let known = self.homes[d as usize];
        if known != Place::Zero { return known }
        let info = self.c.decls[d as usize];
        let t = self.c.vars.settle(info.ty);
        let p = if self.tt.is_ref(t) && !info.mem {
            let l = self.new_local(Ty::Usize);
            if self.is_wide(t) { self.new_local(Ty::Usize); }
            Place::Ptr(l, 0)
        } else {
            self.new_place(t, info.mem)
        };
        if info.mutable || !info.init { self.varying(p, t) }
        self.homes[d as usize] = p;
        p
    }
    /// The references in this variable may be made to refer to something else.
    pub(super) fn varying(&mut self, home: Place, t: Tv) {
        if t < DEF || t == REF_STR || !self.tt.holds(&self.c.vars, t) { return }
        if let Place::Locals(l) = self.own_place(home, t) { self.vary.extend(l..l + self.layout(t).scalars as u32) }
    }
    pub(super) fn set_number(&mut self, first: Option<(u32, Place)>, v: Value) {
        if let Some((_, p)) = first { self.store(p, Ty::Usize, v) }
    }

    /// Over the elements of a list, by reference or copied.
    fn for_elements(&mut self, n: Node, h: Head, decl: Option<u32>, first: Option<(u32, Place)>, copied: bool) {
        let t = self.ty(h.of);
        let elem = if h.over == Over::Bytes { U8 } else { self.elem(t) };
        let e = self.layout(elem);
        let mut v = self.view(h.of);
        // The loop goes over an array as it is now.
        if h.over == Over::Elements(By::Value) && self.is_place(h.of) && self.flags(n.c) & ASG != 0 {
            let copy = self.new_slot(t);
            self.copy(v.at, copy, t);
            v.at = copy;
        }
        let v = self.steady(v, CF | self.flags(n.c));
        // `&x` over references that are given by themselves.
        let led = h.over == Over::Elements(By::Value) && self.p.extra[n.a as usize + 7] & BY_COPY != 0;
        let var = decl.map(|d| { let p = self.variable(d); self.own_place(p, self.c.vars.settle(self.c.decls[d as usize].ty)) });
        self.items(n, h.reverse, self.held(v.len), first, |l, i| {
            let Some(var) = var else { return };
            let from = l.scaled(v.at, i, e);
            if led { return l.copy_led(from, var, elem) }
            if copied { return l.copy(from, var, elem) }
            let at = l.address(from);
            l.store(var, Ty::Usize, at);
        });
    }
    /// Copy what the reference of type `t` at `from` leads to.
    fn copy_led(&mut self, from: Place, to: Place, t: Tv) {
        let of = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
        let from = self.led(from, t);
        self.copy(from, to, of)
    }
    /// A loop over `count` items, the variable for which `set` gives a value.
    fn items(&mut self, n: Node, reverse: bool, count: Held, first: Option<(u32, Place)>, set: impl FnOnce(&mut Self, Value)) {
        let i = self.new_local(Ty::Usize);
        let zero = self.constant(Ty::Usize, 0);
        self.emit(Inst::Set(i, zero));
        let (head, body, next, exit) = (self.label(), self.label(), self.label(), self.label());
        if self.cuts.is_some() { self.loop_header_cuts(n.c, None) }
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let cond = self.compare_words(CmpOp::Lt, Held::Local(i), count);
        self.end(Term::Branch { cond, then: body, els: exit });
        self.place_label(body);
        let k = self.emit(Inst::Get(i));
        self.set_number(first, k);
        let at = if reverse {
            let (n, one) = (self.take(count), self.constant(Ty::Usize, 1));
            let last = self.plain(BinOp::Sub, Ty::Usize, n, one);
            self.plain(BinOp::Sub, Ty::Usize, last, k)
        } else { k };
        set(self, at);
        self.turn(n.c, next, exit);
        self.step(i);
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
    }

    /// Over a vector or array, taking its elements out.
    fn for_taken(&mut self, n: Node, h: Head, decl: Option<u32>, first: Option<(u32, Place)>, by_copy: bool) {
        let t = self.c.ty(h.of);
        let elem = self.elem(t);
        let e = self.layout(elem);
        let vec = self.new_locals(STRING);
        if let Some(Def { kind: Kind::Array, len, .. }) = self.tt.get(t) {
            // Like a vector whose memory is not to be freed.
            let slot = self.new_slot(t);
            self.expr_into(h.of, slot, t);
            let at = self.address(slot);
            let (none, len) = (self.constant(Ty::Usize, 0), self.constant(Ty::Usize, len));
            for (i, v) in [at, none, len].into_iter().enumerate() { self.set_word(vec, i as u32, v) }
        } else { self.expr_into(h.of, vec, t) }
        let Place::Locals(words) = vec else { return };
        let next = self.new_local(Ty::Usize);
        let zero = self.constant(Ty::Usize, 0);
        self.emit(Inst::Set(next, zero));
        self.own_what(What::Rest(words, next, elem));
        let var = match decl {
            Some(d) => { let p = self.variable(d); self.own_place(p, self.c.vars.settle(self.c.decls[d as usize].ty)) }
            // One without a name is freed all the same.
            None if self.tt.owns(&self.c.vars, elem) => self.new_place(elem, false),
            None => Place::Zero,
        };
        let (head, body, on, exit) = (self.label(), self.label(), self.label(), self.label());
        if self.cuts.is_some() { self.loop_header_cuts(n.c, None) }
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        let cond = self.compare_words(CmpOp::Lt, Held::Local(next), Held::Local(Local(words + 2)));
        self.end(Term::Branch { cond, then: body, els: exit });
        self.place_label(body);
        let i = self.emit(Inst::Get(next));
        self.set_number(first, i);
        if var != Place::Zero {
            let from = self.scaled(Place::Ptr(Local(words), 0), i, e);
            if by_copy { self.copy_led(from, var, elem) } else { self.copy(from, var, elem) }
        }
        // From here on it belongs to the variable.
        self.step(next);
        let (base, floor) = self.scope();
        self.loops.push(LoopTo { exit, next: on, to: To::Nowhere, base });
        if !by_copy { if let Some(d) = decl { self.own_decl(d, var, elem) } else { self.own(var, elem) } }
        self.expr(n.c, To::Nowhere);
        self.unwind(base);
        self.floor = floor;
        self.loops.pop();
        self.jump(on);
        self.place_label(on);
        if self.cuts.is_some() && !self.dead { self.carry(exit) }
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
    }

    /// Over a range backwards or in steps, or numbered.
    fn for_steps(&mut self, n: Node, h: Head, decl: Option<u32>, first: Option<(u32, Place)>) {
        let r = self.p.nodes[h.of as usize];
        if is_128_ty(self.ty(r.a)) { return self.for_steps128(n, h, decl, first) }
        let ty = self.scalar(r.a);
        let steps = if h.step == NONE { 0 } else { self.flags(h.step) };
        let a = self.hold(r.a, self.flags(r.b) | steps | CF);
        let b = self.hold(r.b, steps | CF);
        let step = if h.step == NONE { None } else {
            let s = self.number(h.step, 0);
            let cond = self.compare_words(CmpOp::Ne, s, Held::Num(0));
            let pos = self.pos(self.step_site(n, h));
            self.check_text(cond, "assertion failed: step != 0", pos);
            Some(s)
        };
        let var = decl.map(|d| self.variable(d));
        let (cur, last) = (self.new_local(ty), self.new_local(ty));
        let (body, next, exit, start) = (self.label(), self.label(), self.label(), self.label());
        let closed = r.op == range::CLOSED;
        let (x, y) = (self.take(a), self.take(b));
        let cond = self.emit(Inst::Cmp { op: if closed { CmpOp::Le } else { CmpOp::Lt }, ty, a: x, b: y });
        if self.cuts.is_some() { self.loop_header_cuts(n.c, None) }
        self.end(Term::Branch { cond, then: start, els: exit });
        self.place_label(start);
        // Both ends as numbers that are in it.
        let (low, mut high) = (self.take(a), self.take(b));
        if !closed { let one = self.constant(ty, 1); high = self.plain(BinOp::Sub, ty, high, one) }
        let (from, to) = if h.reverse { (high, low) } else { (low, high) };
        self.emit(Inst::Set(cur, from));
        self.emit(Inst::Set(last, to));
        let count = first.map(|_| self.new_local(Ty::Usize));
        if let Some(c) = count { let zero = self.constant(Ty::Usize, 0); self.emit(Inst::Set(c, zero)); }
        self.jump(body);
        self.depth += 1;
        self.place_label(body);
        if let Some(p) = var { let v = self.emit(Inst::Get(cur)); self.store(p, ty, v) }
        if let Some(c) = count { let v = self.emit(Inst::Get(c)); self.set_number(first, v) }
        self.turn(n.c, next, exit);
        // How far is it to the end?
        let (a, b) = (self.emit(Inst::Get(cur)), self.emit(Inst::Get(last)));
        let more = self.label();
        let cond = match step {
            None => self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b }),
            Some(s) => {
                let left = if h.reverse { self.plain(BinOp::Sub, ty, a, b) } else { self.plain(BinOp::Sub, ty, b, a) };
                let same = match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, Ty::I64 => Ty::U64, _ => ty };
                let left = if same == ty { left } else { self.emit(Inst::Cast { from: ty, to: same, a: left }) };
                let left = if same == Ty::Usize { left } else { self.emit(Inst::Cast { from: same, to: Ty::Usize, a: left }) };
                let s = self.take(s);
                self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: left, b: s })
            }
        };
        self.end(Term::Branch { cond, then: exit, els: more });
        self.place_label(more);
        let by = match step {
            None => self.constant(ty, 1),
            Some(s) => { let s = self.take(s); if ty == Ty::Usize { s } else { self.emit(Inst::Cast { from: Ty::Usize, to: ty, a: s }) } }
        };
        let a = self.emit(Inst::Get(cur));
        let v = self.plain(if h.reverse { BinOp::Sub } else { BinOp::Add }, ty, a, by);
        self.emit(Inst::Set(cur, v));
        if let Some(c) = count { self.step(c) }
        self.jump(body);
        self.depth -= 1;
        self.place_label(exit);
    }
    /// The place of the `step_by` in the head of a loop.
    pub(super) fn step_site(&self, n: Node, h: Head) -> u32 {
        let mut id = n.b;
        loop {
            let n = self.p.nodes[id as usize];
            if n.kind != K::Method { return 0 }
            if n.c == 1 && self.p.extra[n.b as usize] == h.step { return self.name_site(n) }
            id = n.a;
        }
    }

    /// Over the characters or parts of a text.
    fn for_text(&mut self, n: Node, h: Head, decl: Option<u32>, first: Option<(u32, Place)>) {
        let pattern = match h.over { Over::Split(p) => p, _ => NONE };
        let later = CF | self.flags(n.c);
        let v = self.view(h.of);
        let v = self.steady(v, if pattern == NONE { later } else { later | self.flags(pattern) });
        let p = if pattern == NONE { View { at: Place::Zero, len: Length::Known(0) } } else { self.pattern(pattern) };
        let byte = self.single_byte(p);
        let p = self.steady(p, later);
        let len = self.held(v.len);
        let var = decl.map(|d| self.variable(d));
        // How much is done, and for `split` also where to look for the next match.
        let (done, look) = (self.new_local(Ty::Usize), self.new_local(Ty::Usize));
        let zero = self.constant(Ty::Usize, 0);
        self.emit(Inst::Set(done, zero));
        self.emit(Inst::Set(look, zero));
        let count = (h.enumerate && first.is_some()).then(|| self.new_local(Ty::Usize));
        if let Some(c) = count { self.emit(Inst::Set(c, zero)); }
        let (head, body, next, exit) = (self.label(), self.label(), self.label(), self.label());
        if self.cuts.is_some() { self.loop_header_cuts(n.c, None) }
        self.jump(head);
        self.depth += 1;
        self.place_label(head);
        if let Over::Words = h.over {
            let args = self.remainder(v, done);
            let skip = self.run(f::trim_start, args, Ty::Usize);
            let old = self.emit(Inst::Get(done));
            let new = self.plain(BinOp::Add, Ty::Usize, old, skip);
            self.emit(Inst::Set(done, new));
        }
        // After the last part of a `split`, `done` is the largest number.
        let op = if pattern == NONE { CmpOp::Lt } else { CmpOp::Le };
        let cond = self.compare_words(op, Held::Local(done), len);
        self.end(Term::Branch { cond, then: body, els: exit });
        self.place_label(body);
        match h.over {
            Over::Chars | Over::CharIndices => {
                if h.over == Over::CharIndices { let i = self.emit(Inst::Get(done)); self.set_number(first, i) }
                self.next_char(v, done, var);
            }
            Over::Split(_) => {
                let from = self.emit(Inst::Get(look));
                let end = self.find(v, p, byte, from);
                let end = self.keep_as(end, Ty::Usize);
                let (found, none, go) = (self.label(), self.label(), self.label());
                let cond = self.compare_words(CmpOp::Le, end, len);
                self.end(Term::Branch { cond, then: found, els: none });
                self.place_label(found);
                self.part_var(v, done, end, var);
                let [at, all] = self.both(v);
                let (i, m) = (self.take(end), self.length(p.len));
                let after = self.run(f::after_match, vec![at, all, i, m], Ty::Usize);
                self.emit(Inst::Set(look, after));
                let after = self.plain(BinOp::Add, Ty::Usize, i, m);
                self.emit(Inst::Set(done, after));
                self.jump(go);
                self.place_label(none);
                self.part_var(v, done, len, var);
                let over = self.constant(Ty::Usize, u64::MAX);
                self.emit(Inst::Set(done, over));
                self.jump(go);
                self.place_label(go);
            }
            _ => {
                let args = self.remainder(v, done);
                let at = args[0];
                let size = self.run(if h.over == Over::Words { f::word_end } else { f::line_size }, args, Ty::Usize);
                let part = if h.over == Over::Words { size } else { self.run(f::line_text, vec![at, size], Ty::Usize) };
                if let Some(p) = var { self.set_part(p, at, part) }
                let old = self.emit(Inst::Get(done));
                let new = self.plain(BinOp::Add, Ty::Usize, old, size);
                self.emit(Inst::Set(done, new));
            }
        }
        if let Some(c) = count { let k = self.emit(Inst::Get(c)); self.set_number(first, k) }
        self.turn(n.c, next, exit);
        if let Some(c) = count { self.step(c) }
        self.jump(head);
        self.depth -= 1;
        self.place_label(exit);
    }
    /// Address and length of what is not done yet.
    fn remainder(&mut self, v: View, done: Local) -> Vec<Value> {
        let [at, len] = self.both(v);
        let done = self.emit(Inst::Get(done));
        vec![self.plain(BinOp::Add, Ty::Usize, at, done), self.plain(BinOp::Sub, Ty::Usize, len, done)]
    }
    /// Let the variable be the text from `done` to `end`.
    fn part_var(&mut self, v: View, done: Local, end: Held, var: Option<Place>) {
        let Some(p) = var else { return };
        let (at, done, end) = (self.address(v.at), self.emit(Inst::Get(done)), self.take(end));
        let (at, len) = (self.plain(BinOp::Add, Ty::Usize, at, done), self.plain(BinOp::Sub, Ty::Usize, end, done));
        self.set_part(p, at, len);
    }
    pub(super) fn set_part(&mut self, var: Place, at: Value, len: Value) { self.set_word(var, 0, at); self.set_word(var, 1, len) }
    /// Read a character and step over it.
    fn next_char(&mut self, v: View, done: Local, var: Option<Place>) {
        let (short, long, go) = (self.label(), self.label(), self.label());
        let args = self.remainder(v, done);
        let c = self.emit(Inst::Load { ty: Ty::U8, addr: args[0], off: 0 });
        let c = self.emit(Inst::Cast { from: Ty::U8, to: Ty::U32, a: c });
        let limit = self.constant(Ty::U32, 128);
        let cond = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U32, a: c, b: limit });
        let c = self.keep_as(c, Ty::U32);
        self.end(Term::Branch { cond, then: short, els: long });
        self.place_label(short);
        let v1 = self.take(c);
        if let Some(p) = var { self.store(p, Ty::U32, v1) }
        self.step(done);
        self.jump(go);
        self.place_label(long);
        let args = self.remainder(v, done);
        let c = self.run(f::decode, vec![args[0]], Ty::U32);
        if let Some(p) = var { self.store(p, Ty::U32, c) }
        let size = self.run(f::char_len, vec![c], Ty::Usize);
        let old = self.emit(Inst::Get(done));
        let new = self.plain(BinOp::Add, Ty::Usize, old, size);
        self.emit(Inst::Set(done, new));
        self.jump(go);
        self.place_label(go);
    }
}
