//! What the compiler does for traits that it knows: ordering values, and default ones. Types that
//! implement one of these by hand are asked for it wherever they are part of something.
use super::*;
use crate::{Form, Known, consts};

/// What `order_value` gives, besides -1, 0 and 1 for less, equal and greater.
const UNORDERED: u64 = 2;

impl Lower<'_, '_, '_> {
    /// Has the declaration of `t` itself an `impl` of this trait?
    pub(super) fn has_own(&self, t: Tv, k: Known) -> bool {
        self.tt.as_struct(t).is_some_and(|s| s.custom & k.bit() != 0)
            || self.tt.is_ref(t) && self.sigs.has_ref_impl(k, self.tt.tests) && self.tt.written(&self.c.vars, t, k)
    }

    /// The trait by which the program itself writes a `t` in this way.
    pub(super) fn own_way(&self, t: Tv, spec: &crate::parse::Spec) -> Option<&'static str> {
        if spec.radix != 0 && !spec.debug { return (!is_int_ty(t) && !is_float_ty(t)).then(|| crate::check::radix_trait(spec.radix)) }
        let k = if spec.debug { Known::Debug } else { Known::Display };
        self.has_own(t, k).then_some(Known::NAMES[k as usize])
    }

    /// Call the function of a known trait that the program gives for `t`, with these addresses. Gives
    /// where the result is, which outlasts this block. `more`: one more argument.
    pub(super) fn ask_trait(&mut self, k: Known, name: &str, t: Tv, args: &[Place], more: Option<Local>) -> (Place, Tv) {
        self.ask_named(Known::NAMES[k as usize], name, t, args, more)
    }
    pub(super) fn ask_named(&mut self, of: &str, name: &str, t: Tv, args: &[Place], more: Option<Local>) -> (Place, Tv) {
        let count = if matches!(of, "PartialEq" | "PartialOrd") { 2 } else { 1 };
        let Some(callee) = self.function_of(of, name, &[t, t][..count]) else { return (Place::Zero, UNIT) };
        let Some((_, ret, _)) = self.header(callee) else { return (Place::Zero, UNIT) };
        let mut list = vec![];
        let several = self.layout(ret).scalars > 1;
        let out = if several { self.new_slot(ret) } else { self.new_place(ret, false) };
        if several { list.push(self.address(out)) }
        for a in args {
            // Unsized receivers pass both the address and its metadata.
            if self.tt.is_unsized(t) { list.extend([self.word(*a, 0), self.word(*a, 1)]); continue }
            let a = self.in_memory(*a, t);
            list.push(self.address(a))
        }
        if let Some(f) = more { list.push(self.emit(Inst::Get(f))) }
        let ty = if several || ret == UNIT || self.layout(ret).scalars == 0 { Ty::Unit } else { self.one_scalar(ret) };
        let caller = if !self.sigs.check_only && of == "Clone" && self.tracks_call(callee) { self.clone_pos.unwrap_or_default() } else { Pos::default() };
        let v = if caller == Pos::default() {
            self.run(callee, list, ty)
        } else {
            self.c.callees.add(callee);
            self.emit(Inst::Call { callee, args: list.into(), ret: ty, caller })
        };
        if ty != Ty::Unit { self.store(out, ty, v) }
        (out, ret)
    }

    /// What a function of a trait of the library is for these types.
    pub(super) fn function_of(&mut self, of: &str, name: &str, types: &[Tv]) -> Option<SymId> {
        let f = self.sigs.look(&format!("::{of}::{name}"), true)?.0;
        self.tt.chosen(f, types)
    }

    // -------------------------------------------- Hashes

    /// Give a value, at a place that outlasts this block, to the `Hasher` of type `h` whose address is in `state`,
    /// in the pieces that Rust gives it in. `whole`: it is what the function being made is for.
    pub(super) fn hash_value(&mut self, p: Place, t: Tv, state: Local, h: Tv, whole: bool) {
        let t = self.c.vars.settle(t);
        if self.dead || t == UNIT { return }
        if is_128_ty(t) {
            let (lo, hi) = self.load128(p);
            let Some(f) = self.function_of("Hasher", &format!("write_{}", crate::item::prim_name(t)), &[h]) else { return };
            let args = vec![self.emit(Inst::Get(state)), lo, hi];
            self.run(f, args, Ty::Unit);
            return;
        }
        if is_single(t) {
            let v = self.load(p, machine(t));
            let v = if t == BOOL { self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U8, a: v }) } else { v };
            return self.hash_scalar(v, match t { BOOL => U8, CHAR => U32, t => t }, state, h);
        }
        if self.is_text(t) {
            let v = self.view_at(p, t);
            let [at, len] = self.both(v);
            let quick = self.is_std_type(h, "FastHash");
            let f = self.sigs.look(if quick { "::FastHash::text" } else { "::hash_text" }, true);
            let Some(f) = f.and_then(|f| self.tt.chosen(f.0, if quick { &[] } else { std::slice::from_ref(&h) })) else { return };
            let args = vec![self.emit(Inst::Get(state)), at, len];
            self.run(f, args, Ty::Unit);
            return;
        }
        match self.tt.get(t) {
            Some(d) if self.tt.is_ref(t) => {
                let to = self.behind_words(t);
                if to != t { return self.hash_asked(p, to, state, h) }
                if self.is_wide(t) { let elem = self.elem(self.elem(t)); let v = self.words_at(p); return self.hash_list(v, elem, state, h) }
                let p = self.led(p, t);
                let p = self.stable(p, CF);
                self.hash_value(p, d.elem, state, h, false);
            }
            Some(d) if !d.kind.is_compound() => { let v = self.view_at(p, t); self.hash_list(v, d.elem, state, h) }
            None if !whole => self.hash_asked(p, t, state, h),
            _ => {
                let shape = self.shape(t);
                if shape.ways.len() > 1 {
                    let (way, tag) = self.way_at(p, &shape);
                    // The numbers of `Ordering` are of a smaller type.
                    let of = if self.is_std_type(t, "Ordering") { I8 } else { self.tt.as_struct(t).map_or(ISIZE, |s| self.tt.numbers_of(s)) };
                    let v = if self.tt.as_struct(t).is_some() { self.variant_number((way, tag), t, machine(of)) } else { self.emit(Inst::Cast { from: tag, to: Ty::I64, a: way }) };
                    self.hash_scalar(v, of, state, h);
                }
                self.for_ways(p, t, |l, ty| l.layout(ty).scalars > 0 || ty != UNIT, |l, (first, count)| {
                    for i in first..first + count {
                        let (p, t) = l.field(p, t, i);
                        l.hash_value(p, t, state, h, false);
                    }
                });
            }
        }
    }
    fn hash_asked(&mut self, p: Place, t: Tv, state: Local, h: Tv) {
        let Some(callee) = self.function_of("Hash", "hash", &[t, h]) else { return };
        let mut args = if self.tt.is_unsized(t) { vec![self.word(p, 0), self.word(p, 1)] } else { let p = self.in_memory(p, t); vec![self.address(p)] };
        args.push(self.emit(Inst::Get(state)));
        self.run(callee, args, Ty::Unit);
    }
    /// A reference to an unsized named type already holds the address and
    /// metadata its methods take. Only slices and str use list operations.
    pub(super) fn behind_words(&self, t: Tv) -> Tv {
        if self.tt.is_ref(t) && self.is_wide(t) && let to = self.elem(t) && self.tt.as_struct(to).is_some() { to } else { t }
    }
    fn is_std_type(&self, t: Tv, name: &str) -> bool { self.tt.as_struct(t).is_some_and(|s| is_std(s.sym) && self.sigs.name(s.sym) == name) }
    fn hash_scalar(&mut self, v: Value, t: Tv, state: Local, h: Tv) {
        let Some(f) = self.function_of("Hasher", &format!("write_{}", crate::item::prim_name(t)), &[h]) else { return };
        let args = vec![self.emit(Inst::Get(state)), v];
        self.run(f, args, Ty::Unit);
    }
    fn hash_list(&mut self, v: View, elem: Tv, state: Local, h: Tv) {
        let elem = self.c.vars.settle(elem);
        let (v, e) = (self.steady(v, CF), self.layout(elem));
        let n = self.length(v.len);
        self.hash_scalar(n, USIZE, state, h);
        if is_int_ty(elem) {
            // All the bytes at once.
            let Some(f) = self.function_of("Hasher", "write", &[h]) else { return };
            let [at, n] = self.both(v);
            let size = self.constant(Ty::Usize, e.size);
            let args = vec![self.emit(Inst::Get(state)), at, self.plain(BinOp::Mul, Ty::Usize, n, size)];
            self.run(f, args, Ty::Unit);
            return;
        }
        self.each(Held::Num(0), self.held(v.len), |l, i| { let p = l.at_index(v.at, i, e); l.hash_value(p, elem, state, h, false) });
    }

    // -------------------------------------------- Order

    /// Compare two values of a type, at places that outlast this block. If they are not equal, how they
    /// differ is put into `out`, and this goes to `done`.
    pub(super) fn order(&mut self, a: Place, b: Place, t: Tv, total: bool, out: Local, done: Label) {
        let t = self.c.vars.settle(t);
        let t = self.behind_words(t);
        if self.dead || t == UNIT { return }
        if is_128_ty(t) {
            let (x, y) = (self.load128(a), self.load128(b));
            let v = self.order128(x, y, t == I128);
            return self.unless_equal(v, out, done);
        }
        if is_single(t) {
            let (x, y) = (self.load(a, machine(t)), self.load(b, machine(t)));
            let v = self.order_of(x, y, machine(t));
            return self.unless_equal(v, out, done);
        }
        if self.is_text(t) {
            let (v, w) = (self.view_at(a, t), self.view_at(b, t));
            let ([p, n], [q, m]) = (self.both(v), self.both(w));
            let v = self.run(f::order_text, vec![p, n, q, m], Ty::I32);
            let zero = self.constant(Ty::I32, 0);
            let v = self.order_of(v, zero, Ty::I32);
            return self.unless_equal(v, out, done);
        }
        let Some(d) = self.tt.get(t).filter(|d| !d.kind.is_compound()) else {
            let k = if total { Known::Ord } else { Known::PartialOrd };
            if self.has_own(t, k) {
                let (p, ret) = self.ask_trait(k, if total { "cmp" } else { "partial_cmp" }, t, &[a, b], None);
                let one = self.constant(Ty::I32, 1);
                let (p, some) = if total { (p, None) } else { let some = self.second(p, ret); (self.field(p, ret, 0).0, Some(some)) };
                if let Some(some) = some {
                    let (fine, none) = (self.label(), self.label());
                    self.end(Term::Branch { cond: some, then: fine, els: none });
                    self.place_label(none);
                    let v = self.constant(Ty::I32, UNORDERED);
                    self.emit(Inst::Set(out, v));
                    self.jump(done);
                    self.place_label(fine);
                }
                // The variants of `Ordering` are 0, 1 and 2.
                let (v, one) = (self.load(p, Ty::U8), if some.is_some() { self.constant(Ty::I32, 1) } else { one });
                let v = self.emit(Inst::Cast { from: Ty::U8, to: Ty::I32, a: v });
                let v = self.plain(BinOp::Sub, Ty::I32, v, one);
                return self.unless_equal(v, out, done);
            }
            if self.tt.as_struct(t).is_some() && !matches!((a, b), (Place::Locals(_), _) | (_, Place::Locals(_))) && self.layout(t).scalars > 1 {
                let callee = self.helper_of(t, if total { Helper::Total } else { Helper::Order });
                let args = vec![self.address(a), self.address(b)];
                let v = self.run(callee, args, Ty::I32);
                return self.unless_equal(v, out, done);
            }
            return self.order_fields(a, b, t, total, out, done);
        };
        let elem = self.c.vars.settle(d.elem);
        if self.tt.is_ref(t) && !self.is_wide(t) {
            let (a, b) = (self.led(a, t), self.led(b, t));
            let (a, b) = (self.stable(a, CF), self.stable(b, CF));
            return self.order(a, b, elem, total, out, done);
        }
        if self.tt.is_ref(t) {
            let elem = self.elem(elem);
            let (v, w) = (self.words_at(a), self.words_at(b));
            return self.order_elements(v, w, elem, total, out, done);
        }
        let (v, w) = (self.view_at(a, t), self.view_at(b, t));
        self.order_elements(v, w, elem, total, out, done);
    }
    /// The same for lists: the first elements that differ count, or else the shorter one is less.
    fn order_elements(&mut self, v: View, w: View, elem: Tv, total: bool, out: Local, done: Label) {
        let (v, w) = (self.steady(v, CF), self.steady(w, CF));
        let (x, y) = (self.length(v.len), self.length(w.len));
        let less = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: x, b: y });
        let n = self.new_local(Ty::Usize);
        let (short, long, join) = (self.label(), self.label(), self.label());
        self.end(Term::Branch { cond: less, then: short, els: long });
        for (label, len) in [(short, v.len), (long, w.len)] {
            self.place_label(label);
            let len = self.length(len);
            self.emit(Inst::Set(n, len));
            self.jump(join);
        }
        self.place_label(join);
        let e = self.layout(elem);
        self.each(Held::Num(0), Held::Local(n), |l, i| {
            let (x, y) = (l.at_index(v.at, i, e), l.at_index(w.at, i, e));
            l.order(x, y, elem, total, out, done);
        });
        let (x, y) = (self.length(v.len), self.length(w.len));
        let v = self.order_of(x, y, Ty::Usize);
        self.unless_equal(v, out, done);
    }
    pub(super) fn order_fields(&mut self, a: Place, b: Place, t: Tv, total: bool, out: Local, done: Label) {
        let shape = self.shape(t);
        // Deriving both traits makes partial_cmp delegate to cmp only when there are no type parameters.
        let total = total || self.tt.as_struct(t).is_some_and(|s| matches!(self.sigs.signature(s.sym),
            Some(Sig::Struct(d)) if d.derives & Known::Ord.bit() != 0 && d.derives & Known::PartialOrd.bit() != 0
                && d.generics.as_ref().is_none_or(|g| g.types.len() == g.numbers.len())));
        if shape.tag != Ty::Unit {
            // Only non-monotone discriminants need the conversion, which may branch.
            let of = self.tt.as_struct(t).map_or(Ty::I64, |s| if machine(self.tt.numbers_of(s)).is_signed() { Ty::I64 } else { Ty::U64 });
            let unordered = self.tt.as_struct(t).is_some_and(|s| self.tt.variants_of(s).windows(2).any(|w| consts::wide(of, w[0].number) > consts::wide(of, w[1].number)));
            let v = if unordered {
                let x = self.way_at(a, &shape);
                let x = self.variant_number(x, t, of);
                let x = self.keep_as(x, of);
                let y = self.way_at(b, &shape);
                let y = self.variant_number(y, t, of);
                let x = self.take(x);
                self.order_of(x, y, of)
            } else {
                let ((x, ty), (y, _)) = (self.way_at(a, &shape), self.way_at(b, &shape));
                self.order_of(x, y, ty)
            };
            self.unless_equal(v, out, done);
        }
        self.for_ways(a, t, |l, ty| l.layout(ty).scalars > 0, |l, (first, count)| {
            for i in first..first + count {
                let ((x, f), (y, _)) = (l.field(a, t, i), l.field(b, t, i));
                l.order(x, y, f, total, out, done);
            }
        });
    }
    /// How two scalars differ, as an i32.
    fn order_of(&mut self, a: Value, b: Value, ty: Ty) -> Value {
        let (lt, gt) = (self.emit(Inst::Cmp { op: CmpOp::Lt, ty, a, b }), self.emit(Inst::Cmp { op: CmpOp::Gt, ty, a, b }));
        let number = |l: &mut Self, a| l.emit(Inst::Cast { from: Ty::Bool, to: Ty::I32, a });
        let (less, more) = (number(self, lt), number(self, gt));
        if !ty.is_float() { return self.plain(BinOp::Sub, Ty::I32, more, less) }
        // Two if none of the three is so: less is -1 = 2 - 3, greater 1 = 2 - 1, and equal 0 = 2 - 2.
        let eq = self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b });
        let same = number(self, eq);
        let (two, three) = (self.constant(Ty::I32, 2), self.constant(Ty::I32, 3));
        let less = self.plain(BinOp::Mul, Ty::I32, less, three);
        let same = self.plain(BinOp::Mul, Ty::I32, same, two);
        let v = self.plain(BinOp::Sub, Ty::I32, two, less);
        let v = self.plain(BinOp::Sub, Ty::I32, v, more);
        self.plain(BinOp::Sub, Ty::I32, v, same)
    }
    fn unless_equal(&mut self, v: Value, out: Local, done: Label) {
        self.emit(Inst::Set(out, v));
        let zero = self.constant(Ty::I32, 0);
        let v = self.emit(Inst::Get(out));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::I32, a: v, b: zero });
        self.or_else(cond, done);
    }
    /// Box, Rc and Reverse forward comparisons to their contents. Keep the usual
    /// comparison path when there is no user implementation to observe the operator.
    pub(super) fn forwards_operator(&self, t: Tv, k: Known) -> bool {
        let t = self.c.vars.settle(t);
        if let Some(s) = self.tt.as_struct(t) {
            if !is_std(s.sym) { return self.has_own(t, k) }
            return (self.is_std_type(t, "Box") || self.is_std_type(t, "Rc") || self.is_std_type(t, "Arc") || self.is_std_type(t, "Reverse") && k == Known::PartialOrd)
                && s.args.first().is_some_and(|t| self.forwards_operator(*t, k));
        }
        if self.tt.is_ref(t) { return self.forwards_operator(self.elem(t), k) }
        let parts = self.tt.parts(t, Kind::Tuple);
        if k == Known::PartialOrd { parts.last().is_some_and(|t| self.forwards_operator(*t, k)) }
        else { parts.iter().any(|t| self.forwards_operator(*t, k)) }
    }

    /// References and the last field of a tuple forward the operator itself.
    /// Earlier fields must use partial_cmp, including its unordered result.
    pub(super) fn order_test(&mut self, a: Place, b: Place, t: Tv, op: u8) -> Value {
        let t = self.c.vars.settle(t);
        let t = self.behind_words(t);
        if !self.forwards_operator(t, Known::PartialOrd) {
            let v = self.order_value(a, b, t, false);
            return self.is_ordered(op, v);
        }
        if self.has_own(t, Known::PartialOrd) {
            let method = ["lt", "le", "gt", "ge"][(op - CMP - 2) as usize];
            let (p, _) = self.ask_trait(Known::PartialOrd, method, t, &[a, b], None);
            return self.load(p, Ty::Bool);
        }
        if self.tt.is_ref(t) && !self.is_wide(t) {
            let (a, b) = (self.led(a, t), self.led(b, t));
            return self.order_test(a, b, self.elem(t), op);
        }
        if let Some(last) = self.tt.parts(t, Kind::Tuple).len().checked_sub(1) {
            let (a, b) = (self.stable(a, CF), self.stable(b, CF));
            if last == 0 {
                let ((a, t), (b, _)) = (self.field(a, t, 0), self.field(b, t, 0));
                return self.order_test(a, b, t, op);
            }
            let (out, result) = (self.new_local(Ty::I32), self.new_local(Ty::Bool));
            let (earlier, done) = (self.label(), self.label());
            for i in 0..last as u32 {
                let ((a, t), (b, _)) = (self.field(a, t, i), self.field(b, t, i));
                self.order(a, b, t, false, out, earlier);
            }
            let ((a, t), (b, _)) = (self.field(a, t, last as u32), self.field(b, t, last as u32));
            let v = self.order_test(a, b, t, op);
            self.emit(Inst::Set(result, v));
            self.jump(done);
            self.place_label(earlier);
            let v = self.emit(Inst::Get(out));
            let v = self.is_ordered(op, v);
            self.emit(Inst::Set(result, v));
            self.jump(done);
            self.place_label(done);
            return self.emit(Inst::Get(result));
        }
        let v = self.order_value(a, b, t, false);
        self.is_ordered(op, v)
    }

    /// How two values differ: -1, 0, 1, or 2 if they have no order.
    pub(super) fn order_value(&mut self, a: Place, b: Place, t: Tv, total: bool) -> Value {
        let t = self.c.vars.settle(t);
        if is_128_ty(t) { let (x, y) = (self.load128(a), self.load128(b)); return self.order128(x, y, t == I128) }
        if is_single(t) && t != UNIT { let (x, y) = (self.load(a, machine(t)), self.load(b, machine(t))); return self.order_of(x, y, machine(t)) }
        let (a, b) = (self.stable(a, CF), self.stable(b, CF));
        self.ordered(|l, out, done| l.order(a, b, t, total, out, done))
    }
    pub(super) fn order_lists(&mut self, a: View, b: View, elem: Tv, total: bool) -> Value { self.ordered(|l, out, done| l.order_elements(a, b, elem, total, out, done)) }
    /// What `compare` puts into the local that it is given, or 0 if it does not go to the label.
    pub(super) fn ordered(&mut self, compare: impl FnOnce(&mut Self, Local, Label)) -> Value {
        let (out, done) = (self.new_local(Ty::I32), self.label());
        compare(self, out, done);
        let zero = self.constant(Ty::I32, 0);
        self.emit(Inst::Set(out, zero));
        self.jump(done);
        self.place_label(done);
        self.emit(Inst::Get(out))
    }
    /// `<` and the like, for how two values differ.
    pub(super) fn is_ordered(&mut self, op: u8, v: Value) -> Value {
        let (cmp, ty, with) = match op - CMP { 2 => (CmpOp::Lt, Ty::I32, 0), 3 => (CmpOp::Le, Ty::I32, 0), 4 => (CmpOp::Eq, Ty::I32, 1), _ => (CmpOp::Lt, Ty::U32, 2) };
        let b = self.constant(ty, with);
        let v = if ty == Ty::U32 { self.emit(Inst::Cast { from: Ty::I32, to: ty, a: v }) } else { v };
        self.emit(Inst::Cmp { op: cmp, ty, a: v, b })
    }

    // -------------------------------------------- Default values

    /// Write what `default()` gives for this type to a place that outlasts this block.
    pub(super) fn default_value(&mut self, p: Place, t: Tv) {
        let t = self.c.vars.settle(t);
        if self.has_own(t, Known::Default) {
            let (q, ret) = self.ask_trait(Known::Default, "default", t, &[], None);
            return self.copy(q, p, ret);
        }
        let choice = self.tt.as_struct(t).and_then(|s| s.variants).is_some();
        if choice {
            let Some(Sig::Struct(sig)) = self.tt.as_struct(t).and_then(|s| self.sigs.signature(s.sym)) else { return };
            let way = sig.variants.iter().flatten().position(|v| v.usual && v.form == Form::Plain).unwrap_or(0);
            return self.set_way(p, t, way as u32);
        }
        if self.tt.kind(t) == Some(Kind::Option) { return self.set_way(p, t, 0) }
        let parts = if self.tt.as_struct(t).is_some() || self.tt.kind(t) == Some(Kind::Tuple) { self.shape(t).parts.len() as u32 } else { 0 };
        if parts > 0 || self.tt.as_struct(t).is_some_and(|s| s.marked()) {
            let shape = self.shape(t);
            self.set_mark(p, &shape);
            for i in 0..parts { let (p, t) = self.field(p, t, i); self.default_value(p, t) }
            return;
        }
        if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) {
            let e = self.layout(d.elem);
            for i in 0..d.len { self.default_value(Self::element(p, e, i), d.elem) }
            return;
        }
        for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() { let zero = self.constant(ty, 0); self.store(Self::part(p, off, i as u32), ty, zero) }
    }

    /// Something that only the generic part of the library writes.
    pub(super) fn own_raw(&mut self, id: u32, n: Node, to: To) -> Value {
        let arg = |l: &Self, i: u32| l.p.extra[(n.b + i) as usize];
        match n.op {
            special::ORDER | special::TOTAL | special::ORDERING => {
                let t = self.ty(arg(self, 0));
                let v = if n.op == special::ORDERING { let v = self.number(arg(self, 0), 0); self.take(v) } else if self.tt.kind(t) == Some(Kind::Slice) {
                    // The place of one without a size would not say how long it is.
                    let (a, b) = (self.view(arg(self, 0)), self.view(arg(self, 1)));
                    self.order_lists(a, b, self.tt.get(t).map_or(UNIT, |d| d.elem), n.op == special::TOTAL)
                } else {
                let a = self.place(arg(self, 0), false);
                let a = self.stable(a, self.flags(arg(self, 1)));
                let b = self.place(arg(self, 1), false);
                self.order_value(a, b, t, n.op == special::TOTAL) };
                if n.op == special::ORDER { return self.finish(v, to) }
                // The variants of `Ordering` are 0, 1 and 2.
                let one = self.constant(Ty::I32, 1);
                let v = self.plain(BinOp::Add, Ty::I32, v, one);
                let v = self.emit(Inst::Cast { from: Ty::I32, to: Ty::U8, a: v });
                let t = self.c.ty(id);
                let p = self.target(to, t);
                self.store(p, Ty::U8, v);
                self.landed(p, t, to);
                NO_VALUE
            }
            special::SHOWN | special::SHOWN_DEBUG => self.shown_by([arg(self, 0), arg(self, 1)], n.op == special::SHOWN_DEBUG, self.c.ty(id), to),
            special::HASHED => {
                let (t, h) = (self.ty(arg(self, 0)), self.ty(arg(self, 1)));
                if self.tt.kind(t) == Some(Kind::Slice) {
                    let v = self.view(arg(self, 0));
                    let state = self.place(arg(self, 1), true);
                    let state = self.address(state);
                    if let Held::Local(state) = self.keep_as(state, Ty::Usize) { self.hash_list(v, self.tt.get(t).map_or(UNIT, |d| d.elem), state, h) }
                    return self.finish(NO_VALUE, unit(to));
                }
                let (p, state) = (self.place(arg(self, 0), false), self.place(arg(self, 1), true));
                let state = self.address(state);
                let p = self.stable(p, CF);
                if let Held::Local(state) = self.keep_as(state, Ty::Usize) { self.hash_value(p, t, state, h, true) }
                self.finish(NO_VALUE, unit(to))
            }
            special::DROPPED => {
                let t = self.c.ty(n.a);
                let held = self.number(arg(self, 0), self.flags(arg(self, 1)));
                let len = self.number(arg(self, 1), 0);
                let len = self.take(len);
                let (at, len) = (self.take(held), self.keep_as(len, Ty::Usize));
                let at = self.stable(Place::Val(at, 0), CF);
                self.drop_elements(at, Held::Num(0), len, t);
                self.finish(NO_VALUE, unit(to))
            }
            special::EMPTIED => {
                let t = self.ty(arg(self, 0));
                let p = self.place(arg(self, 0), false);
                let p = self.stable(p, CF);
                // The words of a `Box`, or of a reference.
                let of = self.tt.boxed(t).or_else(|| self.tt.get(t).filter(|_| self.tt.is_ref(t)).map(|d| self.c.vars.settle(d.elem)));
                if let Some(of) = of { self.drop_boxed(p, of) }
                self.finish(NO_VALUE, unit(to))
            }
            special::ARRAY_LENGTH => {
                let t = self.c.ty(n.a);
                let width = self.tt.width_of(t);
                let v = self.constant(Ty::Usize, if width == u64::MAX && self.tt.gives_one(&self.c.vars, t) { u64::MAX - 1 } else { width });
                self.finish(v, to)
            }
            special::LOUD..=special::IN_PLACE => {
                let v = self.constant(Ty::Bool, self.known_now(n) as u64);
                self.finish(v, to)
            }
            special::KIND_OF => {
                let t = self.c.vars.settle(self.c.ty(n.a));
                let v = self.tt.kind_of(&self.c.vars, t);
                let known = if self.tt.fuse_of(t).is_some() { let t = self.tt.write(t); let t = self.tt.known(&t); self.tt.fused(t) } else { 0 };
                let v = self.constant(Ty::Usize, v | known);
                self.finish(v, to)
            }
            special::ALIGN => {
                let t = self.c.ty(n.a);
                let l = self.layout(t);
                // What says that a value is there has an alignment only here.
                let bare = l.size > 0 && self.tt.is_weightless(&self.c.vars, t);
                let v = self.constant(Ty::Usize, if bare { 1 } else { l.align as u64 });
                self.finish(v, to)
            }
            special::SIZE_OF | special::ALIGN_OF | special::ROOM_OF => {
                let t = self.tt.each_of(&self.c.vars, self.c.ty(n.a));
                let v = match self.tt.exact(&self.c.vars, t) {
                    Ok(e) => {
                        let own = self.layout(t);
                        if self.sigs.raw && (own.size, own.align as u64) != (e.size, e.align) && n.op != special::ROOM_OF {
                            let why = format!("`{}` has another size or alignment here than in Rust, which a program with `unsafe` could see", self.tt.show(&self.c.vars, t));
                            self.p.diags.push(crate::diag("unsupported", n.start, n.end, why));
                        }
                        if n.op == special::ALIGN_OF { e.align } else { e.size }
                    }
                    Err(_) if n.op == special::ROOM_OF => self.layout(t).size,
                    Err(why) => { self.p.diags.push(crate::diag("unsupported", n.start, n.end, why)); 1 }
                };
                let v = self.constant(Ty::Usize, v);
                self.finish(v, to)
            }
            special::SURE_ROOM => {
                let t = self.tt.each_of(&self.c.vars, self.c.ty(n.a));
                let size = self.layout(t).size;
                if self.tt.exact(&self.c.vars, t).map_or(true, |e| e.size != size) {
                    let why = format!("`capacity` of a list of `{}` is not supported, as one takes other room in Pon than in Rust, or that is not known; leave it out", self.tt.show(&self.c.vars, t));
                    self.p.diags.push(crate::diag("unsupported", n.start, n.end, why))
                } else if size == 1 { self.p.diags.push(crate::diag("unsupported", n.start, n.end, "`capacity` of a list of single bytes is not supported, as they may come from text, for which Pon makes other room than Rust; leave it out".into())) }
                let v = self.constant(Ty::Usize, size);
                self.finish(v, to)
            }
            special::TYPE_KEY | special::TYPE_NAME | special::TYPE_NAME_LEN => {
                let t = self.c.vars.settle(self.c.ty(n.a));
                let t = self.tt.write(t);
                let found = if n.op == special::TYPE_KEY { crate::type_text::number(self.sigs, &t).map(Err) } else { crate::type_text::shown(self.sigs, &t).map(Ok) };
                let v = match found {
                    Ok(Err(key)) => self.constant(Ty::Usize, key),
                    Ok(Ok(name)) if n.op == special::TYPE_NAME_LEN => self.constant(Ty::Usize, name.len() as u64),
                    Ok(Ok(name)) => { self.p.strs.push(name); self.emit(Inst::StrAddr(self.p.strs.len() as u32 - 1)) }
                    Err(why) => { self.p.diags.push(crate::diag("unsupported", n.start, n.end, why.0)); self.constant(Ty::Usize, 0) }
                };
                self.finish(v, to)
            }
            special::STEP => {
                // Elements without size are all at one address. There may be so many of them that others would be the number of a niche.
                let size = self.layout(self.c.ty(n.a)).size;
                let v = self.constant(Ty::Usize, size);
                self.finish(v, to)
            }
            special::ON_PANIC => {
                if self.cleanup && !self.dead {
                    let list = self.p.extra[n.b as usize..][..n.c as usize].to_vec();
                    self.on_panic(&list);
                }
                self.finish(NO_VALUE, unit(to))
            }
            special::COPY => {
                let t = self.c.ty(n.a);
                let held = self.number(arg(self, 0), self.flags(arg(self, 1)));
                let from = self.number(arg(self, 1), 0);
                let (from, at) = (self.take(from), self.take(held));
                self.copy(Place::Val(from, 0), Place::Val(at, 0), t);
                self.finish(NO_VALUE, unit(to))
            }
            special::BLANK | special::ZEROED | special::THERE => {
                let t = self.c.ty(id);
                // Of a number, there is nothing to say.
                if n.op == special::THERE && is_single(t) { let v = if t == UNIT { NO_VALUE } else { self.constant(machine(t), 0) }; return self.finish(v, if t == UNIT { unit(to) } else { to }) }
                let p = self.target(to, t);
                let fill = (n.op == special::THERE) as u64;
                if n.op != special::BLANK && !matches!(p, Place::Locals(_) | Place::Zero) {
                    let p = self.stable(p, 0);
                    let byte = self.constant(Ty::I32, fill);
                    self.memset(p, byte, self.layout(t).size);
                }
                if let Place::Locals(_) = p {
                    for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() { let v = self.constant(ty, fill); self.store(Self::part(p, off, i as u32), ty, v) }
                }
                if n.op != special::THERE { self.forget_parts(p, t); }
                self.landed(p, t, to);
                NO_VALUE
            }
            special::ADDRESS => {
                let a = arg(self, 0);
                let at = if self.is_wide(self.c.ty(a)) { self.view(a).at } else { self.place(a, true) };
                let v = self.address(at);
                self.finish(v, to)
            }
            special::EXTENT => {
                let a = arg(self, 0);
                let v = if self.is_wide(self.c.ty(a)) { let v = self.view(a); self.length(v.len) } else { self.constant(Ty::Usize, 0) };
                self.finish(v, to)
            }
            special::REFER => {
                let t = self.c.ty(id);
                let held = self.number(arg(self, 0), if n.c > 1 { self.flags(arg(self, 1)) } else { 0 });
                let len = if n.c > 1 { let l = self.number(arg(self, 1), 0); Some(self.take(l)) } else { None };
                let at = self.take(held);
                let at = self.emit(Inst::Cast { from: Ty::Usize, to: Ty::Usize, a: at });
                let p = self.new_place(t, false);
                self.set_word(p, 0, at);
                if let Some(len) = len { self.set_word(p, 1, len) }
                self.hand(p, t, to, true)
            }
            special::READ | special::PEEK => {
                let t = self.c.ty(id);
                let at = self.number(arg(self, 0), 0);
                let at = self.take(at);
                self.hand(Place::Val(at, 0), t, to, n.op == special::READ)
            }
            special::WRITE => {
                let (at, a) = (arg(self, 0), arg(self, 1));
                let t = self.c.ty(a);
                let held = self.number(at, CF);
                let at = self.take(held);
                let place = self.stable(Place::Val(at, 0), CF);
                self.expr_into(a, place, t);
                self.finish(NO_VALUE, unit(to))
            }
            special::RESUME => {
                let addr = self.expr(arg(self, 0), To::Value);
                let len = self.constant(Ty::Usize, u64::MAX);
                self.emit(Inst::PanicBytes { addr, len, pos: Pos::LIBRARY });
                self.end(Term::Unreachable);
                NO_VALUE
            }
            special::FORGET => {
                let a = arg(self, 0);
                let t = self.c.ty(a);
                let p = self.new_place(t, false);
                self.expr_into(a, p, t);
                self.finish(NO_VALUE, unit(to))
            }
            special::DISCRIM => {
                let a = arg(self, 0);
                let rt = self.c.ty(a);
                let t = self.tt.get(rt).map_or(rt, |d| self.c.vars.settle(d.elem));
                let user = self.tt.as_struct(t).is_some_and(|s| s.variants.is_some());
                let v = if user || matches!(self.tt.kind(t), Some(Kind::Option | Kind::Result)) {
                    let p = self.place(a, true);
                    let shape = self.shape(t);
                    let (way, tag) = self.way_at(p, &shape);
                    if user { self.variant_number((way, tag), t, Ty::I64) } else { self.emit(Inst::Cast { from: tag, to: Ty::I64, a: way }) }
                } else {
                    self.constant(Ty::I64, 0)
                };
                self.finish(v, to)
            }
            _ => {
                let t = self.c.ty(id);
                let kept = self.is_reference(t);
                let p = if kept { self.new_place(t, false) } else { self.target(to, t) };
                let p = self.stable(p, CF);
                if n.op == special::CLONED {
                    let from = self.place(arg(self, 0), false);
                    let from = self.stable(from, CF);
                    self.clone_value(from, p, t);
                } else { self.default_value(p, t) }
                if kept { return self.hand(p, t, to, true) }
                if is_single(t) { let v = self.load(p, machine(t)); return self.finish(v, if t == UNIT { unit(to) } else { to }) }
                self.landed(p, t, to);
                NO_VALUE
            }
        }
    }

    /// What the library asks while code is made: `special::LOUD` and what follows it.
    pub(super) fn known_now(&self, n: Node) -> bool { self.tt.answer(&self.c.vars, n.op, self.c.vars.settle(self.c.ty(n.a))) }
}
