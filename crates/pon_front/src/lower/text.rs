//! Printing, and other ways to make text of values.
use super::*;
use crate::Form;

/// An operand of a macro or comparison that has been evaluated, to be looked at.
#[derive(Clone, Copy)]
pub(super) enum Shown {
    /// `()`
    Nothing,
    Scalar(Held),
    /// The elements of a list or the bytes of a text.
    List(View),
    /// A struct, or in a comparison also an array.
    Place(Place),
}

/// The format `{:?}`.
pub(super) const DEBUG: Spec = Spec { debug: true, plus: false, alternate: false, zero: false, radix: 0, align: 0, fill: None, width: 0, digits: None };

impl Lower<'_, '_> {
    /// Evaluate something to be looked at after expressions with the flags `later`.
    pub(super) fn shown(&mut self, id: u32, later: u8) -> Shown {
        let t = self.ty(id);
        if t == UNIT { self.expr(id, To::Nowhere); return Shown::Nothing }
        if t < PRIMS {
            return Shown::Scalar(if self.leaf(id) && later & ASG == 0 { Held::Later(id) } else { self.hold(id, later) });
        }
        match self.tt.kind(t) {
            None | Some(Kind::Array | Kind::Fault | Kind::Tuple | Kind::Option | Kind::Result) => { let p = self.place(id, false); Shown::Place(self.stable(p, later)) }
            _ => { let v = self.view(id); Shown::List(self.steady(v, later)) }
        }
    }

    pub(super) fn print(&mut self, n: Node, to: To) -> Value {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        let pieces = end..end + n.c as usize;
        let simple = n.op == print::STDOUT && pieces.clone().all(|i| {
            let p = self.p.extra[i];
            if p & PIECE != 0 { return true }
            let t = self.ty(self.p.extra[args + (p & ((1 << SPEC) - 1)) as usize]);
            let spec = self.p.specs[(p >> SPEC) as usize];
            spec.is_plain() && t != UNIT && (t < PRIMS || self.is_text(t)) || t == F64 && spec == Spec { digits: spec.digits, ..Spec::default() }
        });
        if simple {
            let base = self.operands(n, 0);
            for i in pieces {
                let p = self.p.extra[i];
                if p & PIECE != 0 { self.emit(Inst::PrintStr(p & !PIECE)); continue }
                let (k, spec) = ((p & ((1 << SPEC) - 1)) as usize, self.p.specs[(p >> SPEC) as usize]);
                let t = self.ty(self.p.extra[args + k]);
                match self.held[base + k] {
                    Shown::Scalar(h) => {
                        let a = self.take(h);
                        if t == CHAR { self.print_char(a); continue }
                        self.emit(match spec.digits { Some(digits) => Inst::PrintFixed { a, digits }, None => Inst::PrintVal { ty: machine(t), a } });
                    }
                    Shown::List(v) => { let [addr, len] = self.both(v); self.emit(Inst::PrintBytes { addr, len }); }
                    _ => {}
                }
            }
            self.held.truncate(base);
            return self.finish(NO_VALUE, unit(to));
        }
        if n.op == print::STDERR && n.b == 0 {
            for i in pieces {
                let s = self.p.extra[i] & !PIECE;
                let (at, len) = (self.emit(Inst::StrAddr(s)), self.p.strs[s as usize].len() as u64);
                let len = self.constant(Ty::Usize, len);
                self.write_error(at, len);
            }
            return self.finish(NO_VALUE, unit(to));
        }
        let base = self.operands(n, CF);
        let out = self.new_text();
        self.pieces(n, out, base);
        match n.op {
            print::PANIC => { let pos = self.pos(n.start); self.panic_with(out, pos); return NO_VALUE }
            print::STRING => {
                if to == To::Nowhere { self.free_buffer(out); return NO_VALUE }
                return self.deliver(out, STRING, to, false);
            }
            _ => {}
        }
        let (addr, len) = (self.word(out, 0), self.word(out, 2));
        if n.op == print::STDERR { self.write_error(addr, len) } else { self.emit(Inst::PrintBytes { addr, len }); }
        self.free_buffer(out);
        self.finish(NO_VALUE, unit(to))
    }
    pub(super) fn write_error(&mut self, at: Value, len: Value) {
        let two = self.constant(Ty::I32, 2);
        self.emit(Inst::CallC { f: CFn::Write, args: vec![two, at, len] });
    }
    fn print_char(&mut self, c: Value) {
        let (addr, len) = self.encoded(c);
        self.emit(Inst::PrintBytes { addr, len });
    }
    /// The UTF-8 of a character.
    pub(super) fn encoded(&mut self, c: Value) -> (Value, Value) {
        self.slots.push(Slot { size: 4, align: 1 });
        let addr = self.emit(Inst::SlotAddr(SlotId(self.slots.len() as u32 - 1)));
        let len = self.run(f::encode, vec![c, addr], Ty::Usize);
        (addr, len)
    }

    /// Evaluate the arguments of a Print, all of them before anything is written.
    /// Returns where in `held` they are.
    fn operands(&mut self, n: Node, also: u8) -> usize {
        let base = self.held.len();
        let args = n.a as usize..(n.a + n.b) as usize;
        let mut later = also;
        for i in args.clone() { later |= self.flags(self.p.extra[i]) }
        for i in args {
            // `later` covers this argument too, which only makes it cautious.
            let v = self.shown(self.p.extra[i], later);
            self.held.push(v);
        }
        base
    }

    /// A slot with an empty String.
    pub(super) fn new_text(&mut self) -> Place {
        let out = self.new_slot(STRING);
        self.empty(out);
        out
    }
    /// Make the String or vector at `p` an empty one.
    pub(super) fn empty(&mut self, p: Place) {
        let (p, zero) = (self.once(p), self.constant(Ty::Usize, 0));
        for i in 0..3 { self.set_word(p, i, zero) }
    }
    pub(super) fn panic_with(&mut self, out: Place, pos: Pos) {
        let out = self.once(out);
        let (addr, len) = (self.word(out, 0), self.word(out, 2));
        self.emit(Inst::PanicBytes { addr, len, pos });
        self.end(Term::Unreachable);
    }

    /// Append what a Print says to a text. Its operands are in `held` from `base` on.
    fn pieces(&mut self, n: Node, out: Place, base: usize) {
        let end = (n.a + n.b) as usize;
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 { self.say(out, p & !PIECE); continue }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let (what, t) = (self.held[base + k], self.ty(self.p.extra[n.a as usize + k]));
            self.show(out, what, t, self.p.specs[(p >> SPEC) as usize]);
        }
        self.held.truncate(base);
    }
    /// Append a string of `strs`.
    pub(super) fn say(&mut self, out: Place, s: u32) {
        let args = vec![self.address(out), self.emit(Inst::StrAddr(s)), self.constant(Ty::Usize, self.p.strs[s as usize].len() as u64)];
        self.run(f::put, args, Ty::Unit);
    }
    pub(super) fn say_text(&mut self, out: Place, s: &'static str) {
        let s = self.string(s);
        self.say(out, s);
    }
    pub(super) fn string(&mut self, s: &'static str) -> u32 {
        if let Some(t) = self.texts.iter().find(|t| t.0 == s) { return t.1 }
        self.p.strs.push(s.into());
        let i = self.p.strs.len() as u32 - 1;
        self.texts.push((s, i));
        i
    }
    /// Address and length of a text.
    pub(super) fn literal(&mut self, s: &'static str) -> [Value; 2] {
        let i = self.string(s);
        [self.emit(Inst::StrAddr(i)), self.constant(Ty::Usize, s.len() as u64)]
    }
    /// Append bytes that `f` makes of a value.
    fn put(&mut self, f: SymId, out: Place, args: &[Value]) {
        let mut list = vec![self.address(out)];
        list.extend(args);
        self.run(f, list, Ty::Unit);
    }

    /// Append a value of type `t` in a format.
    pub(super) fn show(&mut self, out: Place, what: Shown, t: Tv, f: Spec) {
        let number = t < PRIMS && !matches!(t, UNIT | BOOL | CHAR);
        // These write their quotes and what is between them without regard to a width.
        let quoted = f.debug && (t == CHAR || self.is_text(t));
        let fault = self.tt.kind(t) == Some(Kind::Fault);
        let single = !quoted && (t < PRIMS || self.is_text(t) || fault && !f.debug);
        let shorten = !number && f.digits.is_some();
        let start = if single && (f.width > 0 || f.plus && number || shorten) { let n = self.word(out, 2); Some(self.keep_as(n, Ty::Usize)) } else { None };
        match what {
            Shown::Nothing => self.say_text(out, "()"),
            Shown::Scalar(h) => {
                let v = self.take(h);
                self.show_scalar(out, v, t, f);
            }
            Shown::List(v) if self.is_text(t) => { let v = self.both(v); self.put(if f.debug { f::put_debug } else { f::put }, out, &v) }
            Shown::List(v) => return self.show_list(out, v, t, f),
            Shown::Place(p) if self.tt.kind(t) == Some(Kind::Array) => { let v = self.view_at(p, t); return self.show_list(out, v, t, f) }
            Shown::Place(p) if fault => {
                let args = [self.load(p, Ty::U8), self.constant(Ty::Usize, (t - FAULT) as u64), self.constant(Ty::Bool, f.debug as u64)];
                self.put(f::put_fault, out, &args);
            }
            Shown::Place(p) => return self.show_struct(out, p, t, f),
        }
        let Some(start) = start else { return };
        let width = Held::Num(f.width as u64);
        if shorten { let args = [self.take(start), self.constant(Ty::Usize, f.digits.unwrap_or(0) as u64)]; self.put(f::shorten, out, &args) }
        if f.plus && number { let start = self.take(start); self.put(f::put_plus, out, &[start]) }
        if f.width == 0 { return }
        if f.zero && number {
            let args = [self.take(start), self.take(width), self.constant(Ty::Usize, if f.radix != 0 && f.alternate { 2 } else { 0 })];
            return self.put(f::zeros, out, &args);
        }
        let side = match f.align { b'<' => 0, b'^' => 1, b'>' => 2, _ => 2 * number as u64 };
        let args = [self.take(start), self.take(width), self.constant(Ty::U32, f.fill.unwrap_or(' ') as u64), self.constant(Ty::U32, side)];
        self.put(f::pad, out, &args);
    }

    fn show_scalar(&mut self, out: Place, v: Value, t: Tv, f: Spec) {
        let ty = machine(t);
        let wide = |l: &mut Self, from: Ty, a: Value, to: Ty| if from == to { a } else { l.emit(Inst::Cast { from, to, a }) };
        match t {
            BOOL => self.put(f::put_bool, out, &[v]),
            CHAR => self.put(if f.debug { f::put_debug_char } else { f::put_char }, out, &[v]),
            F64 => match f.digits {
                Some(digits) => {
                    let room = self.constant(Ty::Usize, (pon_ir::FORMAT_ROOM + digits) as u64);
                    self.put(f::room, out, &[room]);
                    let (at, len) = (self.word(out, 0), self.word(out, 2));
                    let buf = self.plain(BinOp::Add, Ty::Usize, at, len);
                    let n = self.emit(Inst::FormatFixed { a: v, digits, buf });
                    let len = self.plain(BinOp::Add, Ty::Usize, len, n);
                    self.set_word(out, 2, len);
                }
                None => self.put(if f.debug { f::put_f64_debug } else { f::put_f64 }, out, &[v]),
            },
            _ if f.radix != 0 => {
                // Negative numbers show the bits they have.
                let same = match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, _ => ty };
                let v = wide(self, ty, v, same);
                let v = wide(self, same, v, Ty::U64);
                let (bits, ten) = match f.radix { b'x' => (4, b'a'), b'X' => (4, b'A'), b'o' => (3, 0), _ => (1, 0) };
                let args = [v, self.constant(Ty::U64, bits), self.constant(Ty::U32, ten as u64), self.constant(Ty::Bool, f.alternate as u64)];
                self.put(f::put_radix, out, &args);
            }
            _ => {
                let (put, to) = if ty.is_signed() { (f::put_i64, Ty::I64) } else { (f::put_u64, Ty::U64) };
                let v = wide(self, ty, v, to);
                self.put(put, out, &[v]);
            }
        }
    }

    fn show_list(&mut self, out: Place, v: View, t: Tv, f: Spec) {
        let elem = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
        let e = self.layout(elem);
        self.say_text(out, "[");
        let v = self.steady(v, CF);
        self.each(Held::Num(0), self.held(v.len), |l, i| {
            let (first, rest) = (l.label(), l.label());
            let (a, b) = (l.emit(Inst::Get(i)), l.constant(Ty::Usize, 0));
            let cond = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a, b });
            l.end(Term::Branch { cond, then: first, els: rest });
            l.place_label(rest);
            l.say_text(out, ", ");
            l.jump(first);
            l.place_label(first);
            let p = l.at_index(v.at, i, e);
            l.show_at(out, p, elem, f);
        });
        self.say_text(out, "]");
    }
    /// Append the value of type `t` at `p`, which outlasts this block.
    pub(super) fn show_at(&mut self, out: Place, p: Place, t: Tv, f: Spec) {
        let what = match self.tt.kind(t) {
            None if t == UNIT => Shown::Nothing,
            None if t < PRIMS => { let v = self.load(p, machine(t)); Shown::Scalar(self.keep_as(v, machine(t))) }
            None | Some(Kind::Fault | Kind::Tuple | Kind::Option | Kind::Result) => Shown::Place(p),
            Some(Kind::Ref | Kind::RefMut) => {
                let inner = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
                if !self.is_wide(t) { let p = self.led(p, t); let p = self.stable(p, CF); return self.show_at(out, p, inner, f) }
                let v = self.words_at(p);
                let v = Shown::List(self.steady(v, CF));
                return self.show(out, v, inner, f);
            }
            Some(_) => { let v = self.view_at(p, t); Shown::List(self.steady(v, CF)) }
        };
        self.show(out, what, t, f);
    }
    fn show_struct(&mut self, out: Place, p: Place, t: Tv, f: Spec) {
        let Some(s) = self.tt.as_struct(t) else { return self.debug_fields(out, p, t, f) };
        let callee = self.sigs.helper(s.sym, Helper::Debug);
        let p = self.in_memory(p, t);
        let p = self.address(p);
        self.put(callee, out, &[p]);
    }
    /// Append a struct, enum, tuple or the like as `{:?}` does.
    pub(super) fn debug_fields(&mut self, out: Place, p: Place, t: Tv, f: Spec) {
        let shape = self.shape(t);
        if shape.tag == Ty::Unit { return self.show_way(out, p, t, 0, f) }
        let done = self.label();
        let labels: Vec<Label> = shape.ways.iter().map(|_| self.label()).collect();
        let cases = labels.iter().enumerate().map(|(i, l)| (i as i128, i as i128, *l)).collect();
        let tag = self.load(p, shape.tag);
        self.branch_on(tag, shape.tag, cases);
        for (way, label) in labels.into_iter().enumerate() {
            self.place_label(label);
            self.show_way(out, p, t, way, f);
            self.jump(done);
        }
        self.place_label(done);
    }
    fn show_way(&mut self, out: Place, p: Place, t: Tv, way: usize, f: Spec) {
        let (first, count) = self.shape(t).ways[way];
        let (mut text, named) = match self.tt.as_struct(t) {
            Some(s) => match self.tt.variants_of(s).get(way) {
                Some(v) => (v.name.to_string(), v.form == Form::Named),
                None => (self.sigs.name(s.sym).to_string(), true),
            },
            None => (match (self.tt.kind(t), way) {
                (Some(Kind::Option), 0) => "None", (Some(Kind::Option), _) => "Some",
                (Some(Kind::Result), 0) => "Ok", (Some(Kind::Result), _) => "Err",
                _ => "",
            }.to_string(), false),
        };
        for i in 0..count {
            let (p, ty) = self.field(p, t, first + i);
            text += match (i, named) { (0, true) => " { ", (0, false) => "(", _ => ", " };
            if named {
                text += self.tt.as_struct(t).map_or("", |s| self.tt.fields_of(s)[(first + i) as usize].name);
                text += ": ";
            }
            self.p.strs.push(std::mem::take(&mut text));
            self.say(out, self.p.strs.len() as u32 - 1);
            self.show_at(out, p, self.c.vars.settle(ty), f);
        }
        if count > 0 { text = if named { " }" } else if count == 1 && self.tt.kind(t) == Some(Kind::Tuple) { ",)" } else { ")" }.into() }
        self.p.strs.push(text);
        self.say(out, self.p.strs.len() as u32 - 1);
    }

    // -------------------------------------------- Comparing with literals

    /// The literal that a view is of.
    fn literal_of(&self, v: View) -> Option<&str> {
        let (Place::Val(at, 0), Length::Known(n)) = (v.at, v.len) else { return None };
        let Some(Inst::StrAddr(s)) = self.insts.get(at.0 as usize) else { return None };
        Some(&*self.p.strs[*s as usize]).filter(|s| s.len() as u64 == n)
    }
    pub(super) fn is_literal(&self, v: View) -> bool { self.literal_of(v).is_some() }
    /// The byte that a pattern consists of, if it is known.
    pub(super) fn single_byte(&self, v: View) -> Option<u8> { self.literal_of(v).filter(|s| s.len() == 1).map(|s| s.as_bytes()[0]) }
    /// Is text `a` the same as `b`, does it begin with it (`STARTS_WITH`) or end with it?
    pub(super) fn matches(&mut self, a: View, b: View, how: Option<u8>) -> Value {
        // A short literal is compared as one or two numbers.
        let Some(want) = self.literal_of(b).filter(|s| s.len() <= 16).map(|s| s.as_bytes().to_vec()) else {
            let args = self.both(a).into_iter().chain(self.both(b)).collect();
            let f = match how { None => f::same_text, Some(method::STARTS_WITH) => f::starts_with, _ => f::ends_with };
            return self.run(f, args, Ty::Bool);
        };
        let [at, len] = self.both(a);
        let size = self.constant(Ty::Usize, want.len() as u64);
        let cond = self.emit(Inst::Cmp { op: if how.is_none() { CmpOp::Eq } else { CmpOp::Ge }, ty: Ty::Usize, a: len, b: size });
        if want.is_empty() { return cond }
        let at = if how == Some(method::ENDS_WITH) { let end = self.plain(BinOp::Add, Ty::Usize, at, len); self.plain(BinOp::Sub, Ty::Usize, end, size) } else { at };
        let (at, result) = (self.keep_as(at, Ty::Usize), self.new_local(Ty::Bool));
        let (long, done) = (self.label(), self.label());
        self.emit(Inst::Set(result, cond));
        self.end(Term::Branch { cond, then: long, els: done });
        self.place_label(long);
        let addr = self.take(at);
        let ty = match want.len() { 1 => Ty::U8, 2 | 3 => Ty::U16, 4..=7 => Ty::U32, _ => Ty::U64 };
        // The last part may overlap the first.
        let ty_last = if want.len() == 3 { Ty::U8 } else { ty };
        let last = want.len() - ty_last.size() as usize;
        let mut all = None;
        for (ty, off) in [(ty, 0), (ty_last, last)] {
            if off == 0 && all.is_some() { break }
            let bits = want[off..off + ty.size() as usize].iter().rev().fold(0, |n, &b| n << 8 | b as u64);
            let (a, b) = (self.emit(Inst::Load { ty, addr, off: off as i32 }), self.constant(ty, bits));
            let same = self.emit(Inst::Cmp { op: CmpOp::Eq, ty, a, b });
            all = Some(match all { Some(all) => self.plain(BinOp::And, Ty::Bool, all, same), None => same });
        }
        if let Some(all) = all { self.emit(Inst::Set(result, all)); }
        self.jump(done);
        self.place_label(done);
        self.emit(Inst::Get(result))
    }

    // -------------------------------------------- Assertions

    pub(super) fn assert_cmp(&mut self, n: Node) {
        let (ok, bad) = (self.label(), self.label());
        let (s, t) = (self.ty(n.a), self.ty(n.b));
        // The values are shown if the assertion fails.
        let a = self.shown(n.a, self.flags(n.b) | CF);
        let b = self.shown(n.b, CF);
        let cond = match (a, b) {
            (Shown::Scalar(x), Shown::Scalar(y)) => {
                let (a, b) = (self.take(x), self.take(y));
                self.emit(Inst::Cmp { op: CMPS[(n.op - CMP) as usize], ty: machine(s), a, b })
            }
            _ => self.same_values(n.op, a, s, b, t),
        };
        self.end(Term::Branch { cond, then: ok, els: bad });
        let (sides, equal, pos) = ([(a, s), (b, t)], n.op == CMP, self.pos(n.start));
        if n.c == NONE { self.later(bad, Rest::Unequal(Box::new(sides), equal, pos)) } else {
            self.place_label(bad);
            let base = self.drops.len();
            self.unequal(sides, equal, n.c, pos);
            self.drops.truncate(base);
        }
        self.place_label(ok);
    }
    /// Panic because of two values. `message` is a Print that says more, or NONE.
    pub(super) fn unequal(&mut self, sides: [(Shown, Tv); 2], equal: bool, message: u32, pos: Pos) {
        let out = self.new_slot(STRING);
        let ty = |t: Tv| if t < PRIMS && t != CHAR { machine(t) } else { Ty::Unit };
        if let [(Shown::Scalar(a), s), (Shown::Scalar(b), t)] = sides && ty(s).is_int() && message == NONE {
            let (f, to) = if ty(s).is_signed() { (f::assert_ints, Ty::I64) } else { (f::assert_uints, Ty::U64) };
            let mut args = vec![];
            for (h, t) in [(a, s), (b, t)] {
                let a = self.take(h);
                args.push(if machine(t) == to { a } else { self.emit(Inst::Cast { from: machine(t), to, a }) });
            }
            args.push(self.constant(Ty::Bool, equal as u64));
            self.put(f, out, &args);
            return self.panic_with(out, pos);
        }
        // Operands of the message may leave, so nothing is written before them.
        let message = (message != NONE).then(|| { let m = self.p.nodes[message as usize]; (m, self.operands(m, CF)) });
        let v = self.constant(Ty::Bool, equal as u64);
        self.put(f::assert_open, out, &[v]);
        if let Some((m, base)) = message {
            self.say_text(out, ": ");
            self.pieces(m, out, base);
        }
        for ((what, t), name) in sides.into_iter().zip(["\n  left: ", "\n right: "]) {
            self.say_text(out, name);
            self.show(out, what, t, DEBUG);
        }
        self.panic_with(out, pos);
    }
}
