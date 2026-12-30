//! Printing, and other ways to make text of values.
use super::*;
use crate::{Form, Known};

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

/// How something is written.
#[derive(Clone, Copy)]
pub(super) struct How {
    spec: Spec,
    /// The width and the number of digits that only show when it runs.
    wide: Option<Held>,
    exact: Option<Held>,
    /// The address of a `Formatter` that says all but whether it is for `{:?}`. The text goes where that says.
    by: Option<Local>,
    /// Nothing went to that `Formatter` yet.
    fresh: bool,
}
/// A part of a value that has begun.
enum Part { Simple(Held), Custom { room: Place, old: Option<Label>, failed: Label } }
impl How {
    pub(super) const fn plain(debug: bool) -> How {
        How { spec: Spec { debug, plus: false, alternate: false, zero: false, radix: 0, align: 0, fill: None, width: 0, digits: None, wide: 0, exact: 0 }, wide: None, exact: None, by: None, fresh: false }
    }
    pub(super) fn by(f: Local, debug: bool) -> How { How { by: Some(f), ..How::plain(debug) } }
}
/// What the standard library says if a `fmt` fails that has no reason to.
const REFUSED: &str = "a formatting trait implementation returned an error when the underlying stream did not";
const NO_STRING: &str = "a formatting trait implementation returned an error when the underlying stream did not: Error";
/// The format `{:?}`.
pub(super) const DEBUG: How = How::plain(true);

impl Lower<'_, '_, '_> {
    /// Evaluate something to be looked at after expressions with the flags `later`.
    pub(super) fn shown(&mut self, id: u32, later: u8) -> Shown {
        if self.sigs.has_ref_impl(Known::Display, self.tt.tests) || self.sigs.has_ref_impl(Known::Debug, self.tt.tests) {
            let raw = self.c.ty(id);
            if self.tt.is_ref(raw) && (self.has_own(raw, Known::Display) || self.has_own(raw, Known::Debug)) {
                let p = self.new_slot(raw);
                self.expr(id, To::Ref(p, self.is_wide(raw)));
                return Shown::Place(p);
            }
        }
        let t = self.ty(id);
        if t == UNIT { self.expr(id, To::Nowhere); return Shown::Nothing }
        if is_single(t) {
            return Shown::Scalar(if self.leaf(id) && later & ASG == 0 { Held::Later(id) } else { self.hold(id, later) });
        }
        match self.tt.kind(t) {
            None if self.tt.is_unsized(t) => Shown::Place(self.object_place(id, later)),
            None | Some(Kind::Array | Kind::Fault | Kind::Tuple | Kind::Option | Kind::Result) => { let p = self.place(id, false); Shown::Place(self.stable(p, later)) }
            _ => { let v = self.view(id); Shown::List(self.steady(v, later)) }
        }
    }

    #[inline(never)]
    pub(super) fn print(&mut self, id: u32, n: Node, to: To) -> Value {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        let pieces = end..end + n.c as usize;
        let simple = n.op == print::STDOUT && pieces.clone().all(|i| {
            let p = self.p.extra[i];
            if p & PIECE != 0 { return true }
            let t = self.ty(self.p.extra[args + (p & ((1 << SPEC) - 1)) as usize]);
            let spec = self.p.specs[(p >> SPEC) as usize];
            spec.is_plain() && t != UNIT && (is_single(t) || self.is_text(t)) || is_float_ty(t) && spec == Spec { digits: spec.digits, ..Spec::default() }
        });
        if simple {
            let base = self.operands(n, 0);
            let one = n.c < 2;
            if !one { self.hold_stream(n.op) }
            for i in pieces {
                let p = self.p.extra[i];
                if p & PIECE != 0 {
                    let text = &self.p.strs[(p & !PIECE) as usize];
                    if text.contains('\0') {
                        let len = text.len() as u64;
                        let (addr, len) = (self.emit(Inst::StrAddr(p & !PIECE)), self.constant(Ty::Usize, len));
                        self.emit(Inst::PrintBytes { addr, len });
                    } else { self.emit(Inst::PrintStr(p & !PIECE)); }
                    continue
                }
                let (k, spec) = ((p & ((1 << SPEC) - 1)) as usize, self.p.specs[(p >> SPEC) as usize]);
                let t = self.ty(self.p.extra[args + k]);
                match self.held[base + k] {
                    Shown::Scalar(h) => {
                        let a = self.take(h);
                        if t == CHAR { self.print_char(a); continue }
                        let inst = match spec.digits {
                            Some(digits) => {
                                let a = if t == F32 { self.emit(Inst::Cast { from: Ty::F32, to: Ty::F64, a }) } else { a };
                                Inst::PrintFixed { a, digits }
                            }
                            None => Inst::PrintVal { ty: machine(t), a },
                        };
                        self.emit(inst);
                    }
                    Shown::List(v) => { let [addr, len] = self.both(v); self.emit(Inst::PrintBytes { addr, len }); }
                    _ => {}
                }
            }
            self.held.truncate(base);
            if !one { self.let_stream() }
            return self.finish(NO_VALUE, unit(to));
        }
        if n.op == print::STDERR && n.b == 0 {
            self.hold_stream(n.op);
            for i in pieces {
                let s = self.p.extra[i] & !PIECE;
                let (at, len) = (self.emit(Inst::StrAddr(s)), self.p.strs[s as usize].len() as u64);
                let len = self.constant(Ty::Usize, len);
                self.write_error(at, len);
            }
            self.let_stream();
            return self.finish(NO_VALUE, unit(to));
        }
        if n.op == print::PANIC && pon_ir::cleanup() && let Some(text) = self.known_text(n) {
            self.p.strs.push(text);
            let (msg, pos) = (self.p.strs.len() as u32 - 1, self.pos(n.start));
            self.end(Term::Panic { msg, pos });
            return NO_VALUE
        }
        let base = self.operands(n, CF);
        // What a `fmt` of the program does may be seen between two pieces.
        let seen = n.op < print::STRING && !self.direct_fmt_safe(n);
        let out = if seen {
            let buf = self.tt.named("::FormatBuffer").unwrap_or(ERR);
            let out = self.new_slot(buf);
            let args = vec![self.address(out), self.constant(Ty::Bool, (n.op == print::STDERR) as u64)];
            self.run_std("fmt_printed", args, Ty::Unit);
            self.spec_flags = 768;
            out
        } else { self.new_text() };
        if n.op == print::ARGS {
            let (list, all) = self.arguments(id, n, out, base, to);
            self.own_temporary(list, all, false);
            return NO_VALUE;
        }
        self.hold_stream(n.op);
        if n.op == print::PANIC {
            let pos = self.pos_of(n);
            self.message(!self.direct_fmt_safe(n), pos, |l| l.pieces(n, out, base));
            self.spec_flags = 0;
            self.panic_with(out, pos);
            return NO_VALUE
        }
        let mut failed = self.label();
        let old = self.fail.replace(failed);
        self.pieces(n, out, base);
        self.fail = old;
        self.spec_flags = 0;
        if self.labels[failed.0 as usize] != UNUSED && n.op < print::STRING {
            // What there is by then has been written.
            let (label, ok) = (std::mem::replace(&mut failed, self.label()), self.label());
            self.jump(ok);
            self.place_label(label);
            self.write_text(n.op, out);
            self.release_stream();
            self.jump(failed);
            self.place_label(ok);
        }
        self.if_jumped(failed, if n.op == print::STRING { NO_STRING } else { REFUSED });
        if n.op == print::STRING {
            if matches!(to, To::Nowhere) { self.free_buffer(out); return NO_VALUE }
            return self.deliver(out, STRING, to, false);
        }
        self.write_text(n.op, out);
        self.let_stream();
        self.free_buffer(out);
        self.finish(NO_VALUE, unit(to))
    }
    /// Print the String at `out`.
    fn write_text(&mut self, op: u8, out: Place) {
        let (addr, len) = (self.word(out, 0), self.word(out, 2));
        if op == print::STDERR { self.write_error(addr, len) } else { self.emit(Inst::PrintBytes { addr, len }); }
    }
    /// Panic where a `fmt` that the program gives says that it could not.
    fn if_jumped(&mut self, label: Label, said: &'static str) {
        if self.labels[label.0 as usize] == UNUSED { return }
        let s = self.string(said);
        self.later(label, Rest::Panic(s, Pos::LIBRARY));
    }
    /// What `write!` hands on, for those who write it in their own way.
    /// Returns where the parts are, which must be freed after that.
    fn arguments(&mut self, id: u32, n: Node, out: Place, base: usize, to: To) -> (Place, Tv) {
        let t = self.c.ty(id);
        let p = self.target(to, t);
        let p = self.stable(p, CF);
        let all = self.tt.named("::FmtParts").unwrap_or(ERR);
        let list = self.new_slot(all);
        let ((text, _), (flag, _)) = (self.field(list, all, 0), self.field(list, all, 1));
        let end = (n.a + n.b) as usize;
        let known = (end..end + n.c as usize).all(|i| {
            let p = self.p.extra[i];
            p & PIECE != 0 || self.p.specs[(p >> SPEC) as usize].is_plain() && self.is_part_of_text(self.p.extra[(n.a + (p & ((1 << SPEC) - 1))) as usize])
        });
        let parts = self.new_slot(STRING);
        self.empty(parts);
        let failed = self.label();
        let old = self.fail.replace(failed);
        self.write_pieces(n, out, base, Some(parts));
        self.held.truncate(base);
        self.fail = old;
        let failed = self.was_reached(failed);
        self.copy(parts, text, STRING);
        self.drop_value(out, STRING);
        let v = self.flag(failed);
        self.store(flag, Ty::Bool, v);
        let at = self.address(list);
        self.set_word(p, 0, at);
        for (i, v) in [(1, 0), (2, 0), (3, 1 + known as u64)] { let v = self.constant(Ty::Usize, v); self.set_word(p, i, v) }
        self.landed(p, t, to);
        (list, all)
    }
    /// rustc takes texts and integers that stand there as part of the text around them.
    fn is_part_of_text(&self, arg: u32) -> bool {
        let node = self.p.nodes[arg as usize];
        node.kind == K::Str || node.kind == K::Lit && !self.p.raw(node.start, node.end).contains(&b'\'')
    }
    /// The same as `pieces`, and whether one could not be written, after which there is nothing more.
    fn pieces_or(&mut self, n: Node, out: Place, base: usize) -> Option<Local> {
        let failed = self.label();
        let old = self.fail.replace(failed);
        self.write_pieces(n, out, base, None);
        self.fail = old;
        self.was_reached(failed)
    }
    /// Did something jump to this label? It joins what is here.
    fn was_reached(&mut self, failed: Label) -> Option<Local> {
        if self.labels[failed.0 as usize] == UNUSED { return None }
        let (flag, join) = (self.new_local(Ty::Bool), self.label());
        for v in [0, 1] {
            if v == 1 { self.place_label(failed) }
            let v = self.constant(Ty::Bool, v);
            self.emit(Inst::Set(flag, v));
            self.jump(join);
        }
        self.place_label(join);
        Some(flag)
    }
    fn flag(&mut self, l: Option<Local>) -> Value { match l { Some(l) => self.emit(Inst::Get(l)), None => self.constant(Ty::Bool, 0) } }
    /// True if formatting `n` cannot invoke a custom `Display`/`Debug` impl
    /// (so it cannot fail with `fmt::Error` and has no formatting side effects).
    pub(super) fn direct_fmt_safe(&self, n: Node) -> bool {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        let ref_impl = self.sigs.has_ref_impl(Known::Display, self.tt.tests) || self.sigs.has_ref_impl(Known::Debug, self.tt.tests);
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 { continue }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[args + k];
            let spec = self.p.specs[(p >> SPEC) as usize];
            let raw = self.c.ty(arg);
            let kind = if spec.debug { Known::Debug } else { Known::Display };
            if self.tt.is_ref(raw) && self.has_own(raw, kind) { return false }
            let t = self.ty(arg);
            if t < PRIMS || self.is_text(t) { continue }
            if ref_impl { return false }
            if !spec.debug && self.tt.kind(t) == Some(Kind::Fault) { continue }
            if spec.debug && !self.tt.custom(&self.c.vars, t, Known::Debug) { continue }
            return false;
        }
        true
    }
    /// Compile-time upper bound in bytes for simple `write!`/`writeln!` formats so
    /// `room()` is guaranteed never to reallocate a stack buffer.
    fn fmt_stack_bound(&self, n: Node) -> Option<u32> {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        let mut total: u32 = 0;
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 {
                total = total.checked_add(self.p.strs[(p & !PIECE) as usize].len().try_into().ok()?)?;
                continue;
            }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[args + k];
            let spec = self.p.specs[(p >> SPEC) as usize];
            if !spec.is_plain() { return None }
            let raw = self.c.ty(arg);
            if self.tt.is_ref(raw) && self.has_own(raw, Known::Display) { return None }
            let t = self.ty(arg);
            let max = match t {
                BOOL => 5,
                CHAR => 4,
                t if is_int_ty(t) && !is_128_ty(t) => 32,
                _ => return None,
            };
            total = total.checked_add(max)?;
            if total > 512 { return None }
        }
        Some(total.max(1))
    }
    /// Lower bound on bytes written by `n`, used to skip speculative `BufWriter`
    /// buffering when the write is already guaranteed to overflow `capacity`.
    fn fmt_min_len(&self, n: Node) -> u32 {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        let mut total: u32 = 0;
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 {
                total = total.saturating_add(self.p.strs[(p & !PIECE) as usize].len().min(u32::MAX as usize) as u32);
                continue;
            }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[args + k];
            let t = self.ty(arg);
            if t == BOOL { total = total.saturating_add(4); }
            else if t == CHAR || is_int_ty(t) || is_float_ty(t) { total = total.saturating_add(1); }
        }
        total
    }
    /// True if `n` can be streamed piece-by-piece directly to `Formatter::write_str` or
    /// `BufWriter::write_all` without heap-allocating `Arguments`.
    fn can_stream_directly(&mut self, n: Node) -> bool {
        if self.sigs.has_ref_impl(Known::Display, self.tt.tests) || self.sigs.has_ref_impl(Known::Debug, self.tt.tests) {
            return false;
        }
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 { continue }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[args + k];
            let spec = self.p.specs[(p >> SPEC) as usize];
            if spec.wide != 0 || spec.exact != 0 { return false }
            let node = self.p.nodes[arg as usize];
            // Foldable literals are merged with adjacent literal pieces by `Arguments`.
            if spec.is_plain() && (node.kind == K::Str || node.kind == K::Lit) { return false }
            let t = self.ty(arg);
            if !self.tt.is_unsized(t) && let Some(way) = self.own_way(t, &spec) {
                if self.function_of(way, "fmt", &[t]).is_none() { return false }
                continue;
            }
            if !spec.is_plain() { return false }
            if self.is_text(t) || t == BOOL || t == CHAR || is_int_ty(t) && !is_128_ty(t) { continue }
            return false;
        }
        true
    }
    fn make_stack_scratch(&mut self) -> Place {
        self.slots.push(Slot { size: 64, align: 8 });
        let buf_addr = self.emit(Inst::SlotAddr(SlotId(self.slots.len() as u32 - 1)));
        let scratch = self.new_slot(STRING);
        self.set_word(scratch, 0, buf_addr);
        let cap = self.constant(Ty::Usize, 64);
        self.set_word(scratch, 1, cap);
        let zero = self.constant(Ty::Usize, 0);
        self.set_word(scratch, 2, zero);
        scratch
    }
    /// Stream pieces of `what` directly without building `Arguments`.
    /// `emit_slice(self, ptr, len, fail)` writes one non-empty byte slice and jumps to `fail` on error.
    /// `emit_custom(self, arg_place, method, spec_local, fail)` invokes a custom `Display`/`Debug` impl and jumps to `fail` on error.
    fn stream_pieces(
        &mut self,
        what: Node,
        base: usize,
        fail: Label,
        mut emit_slice: impl FnMut(&mut Self, Value, Value, Label),
        mut emit_custom: impl FnMut(&mut Self, Place, SymId, Local, Label),
    ) {
        let end = (what.a + what.b) as usize;
        let mut scratch: Option<Place> = None;
        // What is only an empty text is written as such.
        if (end..end + what.c as usize).all(|i| { let p = self.p.extra[i]; p & PIECE != 0 && self.p.strs[(p & !PIECE) as usize].is_empty() }) {
            let [ptr, len] = self.literal("");
            emit_slice(self, ptr, len, fail);
        }
        for i in end..end + what.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 {
                let s_id = p & !PIECE;
                let s_len = self.p.strs[s_id as usize].len();
                if s_len != 0 {
                    let ptr = self.emit(Inst::StrAddr(s_id));
                    let len = self.constant(Ty::Usize, s_len as u64);
                    emit_slice(self, ptr, len, fail);
                }
                continue;
            }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[what.a as usize + k];
            let spec = self.p.specs[(p >> SPEC) as usize];
            let t = self.ty(arg);
            let held = self.held[base + k];
            if let Shown::Place(arg_p) = held && !self.tt.is_unsized(t) && let Some(way) = self.own_way(t, &spec)
                && let Some(method) = self.function_of(way, "fmt", &[t]) {
                let arg_p = self.in_memory(arg_p, t);
                let arg_p = self.stable(arg_p, CF);
                let sc = *scratch.get_or_insert_with(|| self.make_stack_scratch());
                let how = How { spec, ..How::plain(false) };
                let spec_f = self.formatter(sc, how);
                self.c.callees.add(method);
                emit_custom(self, arg_p, method, spec_f, fail);
                continue;
            }
            if self.is_text(t) {
                let Shown::List(v) = held else { unreachable!() };
                let [sp, sl] = self.both(v);
                // One that is empty is written too.
                emit_slice(self, sp, sl, fail);
                continue;
            }
            let sc = *scratch.get_or_insert_with(|| self.make_stack_scratch());
            let zero = self.constant(Ty::Usize, 0);
            self.set_word(sc, 2, zero);
            self.show(sc, held, t, How::plain(false));
            let ptr = self.word(sc, 0);
            let len = self.word(sc, 2);
            if is_int_ty(t) && (t == I128 || machine(t).is_signed()) {
                let b0 = self.load(Place::Val(ptr, 0), Ty::U8);
                let dash = self.constant(Ty::U8, b'-' as u64);
                let is_neg = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U8, a: b0, b: dash });
                let (neg_lbl, pos_lbl, next_lbl) = (self.label(), self.label(), self.label());
                self.end(Term::Branch { cond: is_neg, then: neg_lbl, els: pos_lbl });
                self.place_label(neg_lbl);
                let [mp, ml] = self.literal("-");
                emit_slice(self, mp, ml, fail);
                let p1 = self.word(sc, 0);
                let l1 = self.word(sc, 2);
                let one = self.constant(Ty::Usize, 1);
                let p1 = self.plain(BinOp::Add, Ty::Usize, p1, one);
                let l1 = self.plain(BinOp::Sub, Ty::Usize, l1, one);
                emit_slice(self, p1, l1, fail);
                self.jump(next_lbl);
                self.place_label(pos_lbl);
                let p2 = self.word(sc, 0);
                let l2 = self.word(sc, 2);
                emit_slice(self, p2, l2, fail);
                self.jump(next_lbl);
                self.place_label(next_lbl);
            } else {
                emit_slice(self, ptr, len, fail);
            }
        }
    }
    fn stream_to_bufwriter(
        &mut self,
        what: Node,
        p: Place,
        bw_ty: Tv,
        base: usize,
        out_res: Place,
        ret_ty: Tv,
        done: Label,
    ) {
        let write_all = self.function_of("IoWrite", "write_all", &[bw_ty]).expect("BufWriter::write_all");
        let w_ty = self.c.vars.settle(self.tt.as_struct(bw_ty).unwrap().args[0]);
        let bw_fmt_of = crate::instance::std_item("bufwriter_fmt").unwrap().0;
        let bw_fmt = self.sigs.make(Made::Copy { of: bw_fmt_of, args: vec![self.tt.write(w_ty)] });
        let io_err = self.c.vars.settle(self.tt.parts(ret_ty, Kind::Result)[1]);
        let saved_err_ty = self.tt.compound(Kind::Option, &[io_err]);
        let saved_err = self.new_slot(saved_err_ty);
        self.set_way(saved_err, saved_err_ty, 0);
        let fail = self.label();
        self.stream_pieces(
            what,
            base,
            fail,
            |l, ptr, len, fail| {
                let res_addr = l.address(out_res);
                let bw_addr = l.address(p);
                l.run(write_all, vec![res_addr, bw_addr, ptr, len], Ty::Unit);
                let failed = l.second(out_res, ret_ty);
                let cont = l.label();
                l.end(Term::Branch { cond: failed, then: fail, els: cont });
                l.place_label(cont);
            },
            |l, arg_p, method, spec_f, fail| {
                let res_addr = l.address(out_res);
                let bw_addr = l.address(p);
                let val_addr = l.address(arg_p);
                let fn_addr = l.emit(Inst::FnAddr(method));
                let spec_addr = l.emit(Inst::Get(spec_f));
                let err_addr = l.address(saved_err);
                l.run(bw_fmt, vec![res_addr, bw_addr, val_addr, fn_addr, spec_addr, err_addr], Ty::Unit);
                let failed = l.second(out_res, ret_ty);
                let cont = l.label();
                l.end(Term::Branch { cond: failed, then: fail, els: cont });
                l.place_label(cont);
            },
        );
        self.set_way(out_res, ret_ty, 0);
        self.drop_value(saved_err, saved_err_ty);
        self.jump(done);
        self.place_label(fail);
        self.drop_value(saved_err, saved_err_ty);
        self.jump(done);
    }
    fn stream_to_formatter(
        &mut self,
        what: Node,
        p: Place,
        base: usize,
        ret_ty: Tv,
        result: Local,
        done: Label,
    ) {
        let ws_of = crate::instance::std_item("Formatter::write_str").unwrap().0;
        let write_str = self.sigs.make(Made::Copy { of: ws_of, args: vec![] });
        let call_of = crate::instance::std_item("fmt_stream_call").unwrap().0;
        let stream_call = self.sigs.make(Made::Copy { of: call_of, args: vec![] });
        let tag = self.shape(ret_ty).tag;
        let fail = self.label();
        self.stream_pieces(
            what,
            base,
            fail,
            |l, ptr, len, fail| {
                let f_addr = l.address(p);
                let r = l.run(write_str, vec![f_addr, ptr, len], tag);
                let zero = l.constant(tag, 0);
                let ok = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: tag, a: r, b: zero });
                let cont = l.label();
                l.end(Term::Branch { cond: ok, then: cont, els: fail });
                l.place_label(cont);
            },
            |l, arg_p, method, spec_f, fail| {
                let f_addr = l.address(p);
                let val_addr = l.address(arg_p);
                let fn_addr = l.emit(Inst::FnAddr(method));
                let spec_addr = l.emit(Inst::Get(spec_f));
                let r = l.run(stream_call, vec![f_addr, val_addr, fn_addr, spec_addr], tag);
                let zero = l.constant(tag, 0);
                let ok = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: tag, a: r, b: zero });
                let cont = l.label();
                l.end(Term::Branch { cond: ok, then: cont, els: fail });
                l.place_label(cont);
            },
        );
        let zero = self.constant(Ty::Bool, 0);
        self.emit(Inst::Set(result, zero));
        self.jump(done);
        self.place_label(fail);
        let one = self.constant(Ty::Bool, 1);
        self.emit(Inst::Set(result, one));
        self.jump(done);
    }
    fn ok_io_result(&mut self, t: Tv, to: To) -> Value {
        if matches!(to, To::Nowhere) || self.dead { return NO_VALUE }
        let p = self.target(to, t);
        self.set_way(p, t, 0);
        self.landed(p, t, to);
        NO_VALUE
    }
    /// `write!` to a known standard writer (`String`, `Formatter`, `Vec<u8>`, `BufWriter`,
    /// `Stdout`, `StdoutLock`) formats directly without building `Arguments`. None if `n` is something else.
    #[inline(never)]
    pub(super) fn write_at_once(&mut self, id: u32, n: Node, to: To) -> Option<Value> {
        if n.c != 2 { return None }
        let [place, arg] = [0, 1].map(|i| self.p.extra[(n.b + i) as usize]);
        let what = self.p.nodes[arg as usize];
        if what.kind != K::Print || what.op != print::ARGS { return None }
        let callee = SymId(n.a);
        let of = match self.sigs.made_from(callee).as_deref() {
            Some(Made::Copy { of, .. }) => *of,
            Some(_) => return None,
            None => callee,
        };
        if !is_std(of) { return None }
        let header_self = self.header(callee)?.0[0];
        let mut t = header_self;
        let mut depth = 0u32;
        while let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)) {
            t = self.c.vars.settle(d.elem);
            depth += 1;
        }
        enum FastWrite { String, Formatter, VecU8, BufWriter, Stdout }
        let kind = if t == STRING {
            FastWrite::String
        } else if self.tt.get(t).is_some_and(|d| d.kind == Kind::Vec && self.c.vars.settle(d.elem) == U8) {
            FastWrite::VecU8
        } else if let Some(s) = self.tt.as_struct(t) && crate::is_std(s.sym) {
            match self.sigs.name(s.sym) {
                "Formatter" => FastWrite::Formatter,
                "BufWriter" => FastWrite::BufWriter,
                "Stdout" | "StdoutLock" => FastWrite::Stdout,
                _ => return None,
            }
        } else {
            return None;
        };
        let safe_direct = self.direct_fmt_safe(what);
        let can_stream = match kind {
            FastWrite::Formatter => self.can_stream_directly(what),
            FastWrite::BufWriter => self.can_stream_directly(what)
                && self.tt.as_struct(t).is_some_and(|s| !s.args.is_empty())
                && self.function_of("IoWrite", "write_all", &[t]).is_some(),
            _ => false,
        };
        if matches!(kind, FastWrite::Stdout) && !safe_direct {
            return None;
        }
        if matches!(kind, FastWrite::BufWriter) && !safe_direct && !can_stream {
            return None;
        }
        let mut p = self.place(place, true);
        let mut cur = self.c.ty(place);
        if self.tt.is_ref(cur) { cur = self.c.vars.settle(self.tt.get(cur).unwrap().elem); }
        while self.tt.is_ref(cur) {
            p = self.led(p, cur);
            cur = self.c.vars.settle(self.tt.get(cur).unwrap().elem);
        }
        let p = self.stable(p, CF | what.flags | ASG);
        let base = self.operands(what, CF);
        match kind {
            FastWrite::Formatter => {
                // Only a formatter forwarding to an observable writer needs
                // streaming. Evaluate the receiver and operands once, before
                // branching, so both paths use the same borrows and temporaries.
                let (stream, direct, done) = (self.label(), self.label(), self.label());
                let result = self.new_local(Ty::Bool);
                let ret_ty = self.c.ty(id);
                // If nobody sees the pieces, they can go out together.
                let (flags, bit, bits) = (self.word(p, 1), self.constant(Ty::Usize, 256), self.constant(Ty::Usize, if safe_direct { 768 } else { 256 }));
                let flags = self.plain(BinOp::And, Ty::Usize, flags, bits);
                let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: flags, b: bit });
                self.end(Term::Branch { cond, then: stream, els: direct });
                self.place_label(direct);
                let at = self.word(p, 0);
                let out = self.stable(Place::Val(at, 0), CF);
                let failed = self.pieces_or(what, out, base);
                let v = self.flag(failed);
                self.emit(Inst::Set(result, v));
                if safe_direct {
                    let (flags, bit) = (self.word(p, 1), self.constant(Ty::Usize, 512));
                    let flags = self.plain(BinOp::And, Ty::Usize, flags, bit);
                    let cond = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: flags, b: bit });
                    let ready = self.label();
                    self.end(Term::Branch { cond, then: ready, els: done });
                    self.place_label(ready);
                    let at = self.address(p);
                    let v = self.run_std("fmt_ready", vec![at], Ty::Bool);
                    self.emit(Inst::Set(result, v));
                }
                self.jump(done);
                self.place_label(stream);
                if can_stream {
                    self.stream_to_formatter(what, p, base, ret_ty, result, done);
                    self.held.truncate(base);
                } else {
                    let args = self.c.ty(arg);
                    let packet = self.new_slot(args);
                    let text = self.new_text();
                    let (list, all) = self.arguments(arg, what, text, base, To::Place(packet));
                    let mut recv = self.address(p);
                    for _ in 1..depth {
                        let slot = self.new_slot(USIZE);
                        self.store(slot, Ty::Usize, recv);
                        recv = self.address(slot);
                    }
                    let mut words = vec![recv];
                    let by_addr = by_address(&self.tt, &self.c.vars, &[header_self, args], ret_ty).unwrap_or(0);
                    if by_addr & (1 << 1) != 0 {
                        words.push(self.address(packet));
                    } else {
                        for (i, (ty, off)) in self.scalars(args).into_iter().enumerate() {
                            words.push(self.load(Self::part(packet, off, i as u32), ty));
                        }
                    }
                    let tag = self.shape(ret_ty).tag;
                    let r = self.run(callee, words, tag);
                    self.drop_value(list, all);
                    let zero = self.constant(tag, 0);
                    let v = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: tag, a: r, b: zero });
                    self.emit(Inst::Set(result, v));
                    self.jump(done);
                }
                self.place_label(done);
                let v = self.emit(Inst::Get(result));
                Some(self.formatted(v, ret_ty, to))
            }
            FastWrite::String => {
                let out = self.in_memory(p, STRING);
                let failed = self.pieces_or(what, out, base);
                self.held.truncate(base);
                if out != p { self.copy(out, p, STRING) }
                let v = self.flag(failed);
                Some(self.formatted(v, self.c.ty(id), to))
            }
            FastWrite::VecU8 => {
                let out = self.in_memory(p, t);
                let failed = self.label();
                let old = self.fail.replace(failed);
                self.write_pieces(what, out, base, None);
                self.held.truncate(base);
                self.fail = old;
                if out != p { self.copy(out, p, t) }
                if self.labels[failed.0 as usize] != UNUSED {
                    let s = self.string(REFUSED);
                    self.later(failed, Rest::Panic(s, Pos::LIBRARY));
                }
                Some(self.ok_io_result(self.c.ty(id), to))
            }
            FastWrite::BufWriter => {
                let p = self.in_memory(p, t);
                let ret_ty = self.c.ty(id);
                let dst = if matches!(to, To::Nowhere) { Place::Zero } else { let d = self.target(to, ret_ty); self.stable(d, CF) };
                let res = if matches!(to, To::Nowhere) { Place::Zero } else if matches!(dst, Place::Locals(_)) { self.new_slot(ret_ty) } else { dst };
                let done = self.label();
                if !safe_direct {
                    // Custom Display/Debug: stream directly through BufWriter::write_all
                    // and bufwriter_fmt without heap-allocating Arguments.
                    let out_res = if matches!(to, To::Nowhere) { self.new_slot(ret_ty) } else { res };
                    let stream_end = if matches!(to, To::Nowhere) { self.label() } else { done };
                    self.stream_to_bufwriter(what, p, t, base, out_res, ret_ty, stream_end);
                    self.held.truncate(base);
                    if matches!(to, To::Nowhere) {
                        self.place_label(stream_end);
                        self.drop_value(out_res, ret_ty);
                        self.jump(done);
                    }
                    self.place_label(done);
                    if !matches!(to, To::Nowhere) {
                        if res != dst { self.copy(res, dst, ret_ty) }
                        self.landed(dst, ret_ty, to);
                    }
                    return Some(NO_VALUE);
                }
                let (cap_place, _) = self.field(p, t, 2);
                let (pending, _) = self.field(p, t, 3);
                let old_len = self.word(pending, 2);
                let cap = self.load(cap_place, Ty::Usize);
                let avail = self.plain(BinOp::Sub, Ty::Usize, cap, old_len);
                let (fast, overflow) = (self.label(), self.label());
                if let Some(bound) = self.fmt_stack_bound(what) {
                    // Guaranteed upper bound: check before formatting so overflowing
                    // writes never format twice or touch `pending`.
                    let need = self.constant(Ty::Usize, bound as u64);
                    let fits = self.emit(Inst::Cmp { op: CmpOp::Gt, ty: Ty::Usize, a: avail, b: need });
                    self.end(Term::Branch { cond: fits, then: fast, els: overflow });
                    self.place_label(fast);
                    self.write_pieces(what, pending, base, None);
                    if !matches!(to, To::Nowhere) { self.set_way(res, ret_ty, 0); }
                    self.jump(done);
                } else {
                    let old_len = self.keep_as(old_len, Ty::Usize);
                    let min_len = self.fmt_min_len(what);
                    let need = self.constant(Ty::Usize, min_len as u64);
                    let may_fit = self.emit(Inst::Cmp { op: CmpOp::Gt, ty: Ty::Usize, a: avail, b: need });
                    let (ok, rollback) = (self.label(), self.label());
                    self.end(Term::Branch { cond: may_fit, then: fast, els: overflow });
                    self.place_label(fast);
                    self.write_pieces(what, pending, base, None);
                    let new_len = self.word(pending, 2);
                    let cap = self.load(cap_place, Ty::Usize);
                    // A piece that fills the empty buffer goes on at once in Rust, so a full one is left to the slow way.
                    let fits = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::Usize, a: new_len, b: cap });
                    self.end(Term::Branch { cond: fits, then: ok, els: rollback });
                    self.place_label(ok);
                    if !matches!(to, To::Nowhere) { self.set_way(res, ret_ty, 0); }
                    self.jump(done);
                    self.place_label(rollback);
                    let old = self.take(old_len);
                    self.set_word(pending, 2, old);
                    self.jump(overflow);
                }
                self.place_label(overflow);
                let out_res = if matches!(to, To::Nowhere) { self.new_slot(ret_ty) } else { res };
                if can_stream {
                    let stream_end = if matches!(to, To::Nowhere) { self.label() } else { done };
                    self.stream_to_bufwriter(what, p, t, base, out_res, ret_ty, stream_end);
                    self.held.truncate(base);
                    if matches!(to, To::Nowhere) {
                        self.place_label(stream_end);
                        self.drop_value(out_res, ret_ty);
                        self.jump(done);
                    }
                } else {
                    let args_ty = self.c.ty(arg);
                    let packet = self.new_slot(args_ty);
                    let text = self.new_text();
                    let (list, all) = self.arguments(arg, what, text, base, To::Place(packet));
                    let mut recv = self.address(p);
                    for _ in 1..depth {
                        let slot = self.new_slot(USIZE);
                        self.store(slot, Ty::Usize, recv);
                        recv = self.address(slot);
                    }
                    let mut words = vec![self.address(out_res), recv];
                    let by_addr = by_address(&self.tt, &self.c.vars, &[header_self, args_ty], ret_ty).unwrap_or(0);
                    if by_addr & (1 << 1) != 0 {
                        words.push(self.address(packet));
                    } else {
                        for (i, (ty, off)) in self.scalars(args_ty).into_iter().enumerate() {
                            words.push(self.load(Self::part(packet, off, i as u32), ty));
                        }
                    }
                    self.run(callee, words, Ty::Unit);
                    self.drop_value(list, all);
                    if matches!(to, To::Nowhere) { self.drop_value(out_res, ret_ty); }
                    self.jump(done);
                }
                self.place_label(done);
                if !matches!(to, To::Nowhere) {
                    if res != dst { self.copy(res, dst, ret_ty) }
                    self.landed(dst, ret_ty, to);
                }
                Some(NO_VALUE)
            }
            FastWrite::Stdout => {
                let (out, stacked) = if let Some(bound) = self.fmt_stack_bound(what) {
                    let size = (bound + 7) & !7;
                    self.slots.push(Slot { size, align: 8 });
                    let buf_addr = self.emit(Inst::SlotAddr(SlotId(self.slots.len() as u32 - 1)));
                    let out = self.new_slot(STRING);
                    self.set_word(out, 0, buf_addr);
                    let cap = self.constant(Ty::Usize, size as u64);
                    self.set_word(out, 1, cap);
                    let zero = self.constant(Ty::Usize, 0);
                    self.set_word(out, 2, zero);
                    (out, true)
                } else {
                    (self.new_text(), false)
                };
                self.write_pieces(what, out, base, None);
                self.held.truncate(base);
                let of = crate::instance::std_item("output_all").unwrap().0;
                let output_all = self.sigs.make(Made::Copy { of, args: vec![] });
                let ret_ty = self.c.ty(id);
                let dst = if matches!(to, To::Nowhere) { Place::Zero } else { self.target(to, ret_ty) };
                let res = if matches!(to, To::Nowhere) || matches!(dst, Place::Locals(_)) { self.new_slot(ret_ty) } else { dst };
                let (addr, len) = (self.word(out, 0), self.word(out, 2));
                let res_addr = self.address(res);
                self.run(output_all, vec![res_addr, addr, len], Ty::Unit);
                if !stacked { self.free_buffer(out); }
                if matches!(to, To::Nowhere) {
                    self.drop_value(res, ret_ty);
                } else {
                    if res != dst { self.copy(res, dst, ret_ty) }
                    self.landed(dst, ret_ty, to);
                }
                Some(NO_VALUE)
            }
        }
    }
    /// The `fmt::Result` for whether it failed.
    fn formatted(&mut self, failed: Value, t: Tv, to: To) -> Value {
        if matches!(to, To::Nowhere) || self.dead { return NO_VALUE }
        let tag = self.shape(t).tag;
        let v = if tag == Ty::Bool { failed } else { self.emit(Inst::Cast { from: Ty::Bool, to: tag, a: failed }) };
        let p = self.target(to, t);
        self.store(p, tag, v);
        self.landed(p, t, to);
        NO_VALUE
    }
    /// What `Display::fmt` and `Debug::fmt` do for a type that has none of its own.
    pub(super) fn shown_by(&mut self, args: [u32; 2], debug: bool, t: Tv, to: To) -> Value {
        // `self`, which may lead to another reference.
        let of = self.c.ty(args[0]);
        let inner = self.tt.get(of).map_or(UNIT, |d| self.c.vars.settle(d.elem));
        let what = if self.is_wide(of) || of == REF_STR { let v = self.view(args[0]); Err(self.steady(v, CF)) } else { let p = self.place(args[0], false); Ok(self.stable(p, CF)) };
        let f = self.place(args[1], true);
        let f = self.address(f);
        let Held::Local(f) = self.keep_as(f, Ty::Usize) else { return NO_VALUE };
        let failed = self.label();
        self.fail = Some(failed);
        let how = How::by(f, debug);
        match what { Ok(p) => self.show_at(Place::Zero, p, inner, how), Err(v) => self.show(Place::Zero, Shown::List(v), if of == REF_STR { STR } else { inner }, how) }
        self.ready(f);
        self.fail = None;
        let failed = self.was_reached(failed);
        let v = self.flag(failed);
        self.formatted(v, t, to)
    }
    /// Call a function of the library that is written in Pon and has no type parameters.
    fn run_std(&mut self, name: &str, args: Vec<Value>, ret: Ty) -> Value {
        let of = crate::instance::std_item(name).unwrap().0;
        let callee = self.sigs.make(Made::Copy { of, args: vec![] });
        self.run(callee, args, ret)
    }
    /// Everything that `f` has got goes out, before something of the program follows.
    fn ready(&mut self, f: Local) {
        let f = self.emit(Inst::Get(f));
        let failed = self.run_std("fmt_ready", vec![f], Ty::Bool);
        self.unless_failed(failed)
    }
    /// Begin a part of a value that `{:#?}` gives lines of its own. If a `fmt` of the program takes
    /// part, `room` is where a `Formatter` for the part can be. Gives the one that the part goes to.
    fn part_begins(&mut self, f: Local, args: [Value; 2], room: Option<Place>) -> (Local, Part) {
        let Some(room) = room else {
            let start = self.run_by(f::item, f, &args, Ty::Usize);
            return (f, Part::Simple(self.keep_as(start, Ty::Usize)));
        };
        let args = vec![self.emit(Inst::Get(f)), args[0], args[1], self.address(room)];
        let at = self.run_std("fmt_item", args, Ty::Usize);
        let by = self.new_local(Ty::Usize);
        self.emit(Inst::Set(by, at));
        let zero = self.constant(Ty::Usize, 0);
        let failed = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a: at, b: zero });
        self.unless_failed(failed);
        let failed = self.label();
        (by, Part::Custom { room, old: self.fail.replace(failed), failed })
    }
    fn part_ends(&mut self, by: Local, part: Part) {
        let (room, old, failed) = match part {
            Part::Simple(start) => { let start = self.take(start); self.run_by(f::item_done, by, &[start], Ty::Unit); return }
            Part::Custom { room, old, failed } => (room, old, failed),
        };
        self.fail = old;
        let failed = self.was_reached(failed);
        let args = vec![self.emit(Inst::Get(by)), self.address(room), self.flag(failed)];
        let failed = self.run_std("fmt_item_done", args, Ty::Bool);
        self.unless_failed(failed)
    }
    /// The words of a `FmtPart` of std.pon, if one is needed for the parts of something.
    fn room_for_part(&mut self, custom: bool) -> Option<Place> {
        if !custom { return None }
        self.slots.push(Slot { size: 96, align: 8 });
        Some(Place::Slot(SlotId(self.slots.len() as u32 - 1), 0))
    }
    pub(super) fn write_error(&mut self, at: Value, len: Value) {
        self.run(f::write_stderr, vec![at, len], Ty::Unit);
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

    /// What a Print says if rustc knows it: strings and whole numbers that are written there are part of the text. But
    /// `"{}"` alone is made from its value.
    fn known_text(&self, n: Node) -> Option<String> {
        let (args, end) = (n.a as usize, (n.a + n.b) as usize);
        if n.c < 2 { return None }
        let mut text = String::new();
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 { text += &self.p.strs[(p & !PIECE) as usize]; continue }
            let mut id = self.p.extra[args + (p & ((1 << SPEC) - 1)) as usize];
            while let Node { kind: K::Ref, a, .. } = self.p.nodes[id as usize] { id = a }
            let node = self.p.nodes[id as usize];
            if !self.p.specs[(p >> SPEC) as usize].is_plain() { return None }
            match node.kind {
                // Constants have become strings too.
                K::Str if self.p.src(node.start, node.end).iter().find(|c| !matches!(c, b'(' | b'&' | b' ')).is_some_and(|c| matches!(c, b'"' | b'r')) && self.p.src(node.start, node.end).contains(&b'"') => text += &self.p.strs[node.a as usize],
                K::Lit if is_int_ty(self.ty(id)) && self.p.src(node.start, node.end).first() != Some(&b'b') => text += &(node.a as u64 | (node.b as u64) << 32).to_string(),
                _ => return None,
            }
        }
        Some(text)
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
    /// Make a part of the message of a panic. If `own`, a `fmt` of the program may run there, and a panic in it ends
    /// the program, see `begin_message` of the runtime.
    pub(super) fn message(&mut self, own: bool, pos: Pos, make: impl FnOnce(&mut Self)) {
        if own && !self.dead && pon_ir::cleanup() {
            // Within the message of another panic Rust does not make this one.
            let cond = self.run_std("message_begins", vec![], Ty::Bool);
            let (inner, first) = (self.label(), self.label());
            self.end(Term::Branch { cond, then: inner, els: first });
            self.place_label(inner);
            let s = self.string("");
            let (addr, len) = (self.emit(Inst::StrAddr(s)), self.constant(Ty::Usize, 0));
            self.emit(Inst::PanicBytes { addr, len, pos });
            self.end(Term::Unreachable);
            self.place_label(first);
        }
        let failed = self.label();
        let old = self.fail.replace(failed);
        make(self);
        self.fail = old;
        // If a `fmt` gives an error, the panic says what there was by then.
        if self.labels[failed.0 as usize] != UNUSED {
            self.jump(failed);
            self.place_label(failed);
        }
        if own { self.message_ends() }
    }
    fn message_ends(&mut self) {
        if self.dead || !pon_ir::cleanup() { return }
        self.run_std("message_ends", vec![], Ty::Unit);
    }
    /// Whether showing a value of this type with `{:?}` may run a `fmt` of the program.
    pub(super) fn own_debug(&self, t: Tv) -> bool {
        !(t < PRIMS || self.is_text(t)) && (self.sigs.has_ref_impl(Known::Debug, self.tt.tests) || self.tt.custom(&self.c.vars, t, Known::Debug))
    }
    pub(super) fn panic_with(&mut self, out: Place, pos: Pos) {
        if self.cleanup { self.own(out, STRING) }
        let out = self.once(out);
        let (addr, len) = (self.word(out, 0), self.word(out, 2));
        self.emit(Inst::PanicBytes { addr, len, pos });
        self.end(Term::Unreachable);
    }

    /// Append what a Print says to a text. Its operands are in `held` from `base` on.
    fn pieces(&mut self, n: Node, out: Place, base: usize) { self.write_pieces(n, out, base, None); self.held.truncate(base) }
    /// `kind` is what `fmt_render` in std.pon asks for, `room` a `Formatter` with the width that is still to be filled.
    fn save_piece(&mut self, parts: Place, out: Place, kind: u64, custom: Option<(Place, SymId, Local)>, room: Option<Local>) {
        let mut args = vec![self.address(parts), self.address(out)];
        if let Some((p, method, spec)) = custom {
            self.c.callees.add(method);
            args.extend([self.address(p), self.emit(Inst::FnAddr(method)), self.emit(Inst::Get(spec))]);
        } else {
            args.extend([self.constant(Ty::Usize, kind), self.constant(Ty::Usize, 0)]);
            args.push(match room { Some(f) => self.emit(Inst::Get(f)), None => self.constant(Ty::Usize, 0) });
        }
        let of = crate::instance::std_item("fmt_push").unwrap().0;
        let callee = self.sigs.make(Made::Copy { of, args: vec![] });
        self.run(callee, args, Ty::Unit);
    }
    fn write_pieces(&mut self, n: Node, out: Place, base: usize, parts: Option<Place>) {
        let end = (n.a + n.b) as usize;
        let pos = self.pos_of(n);
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 { continue }
            let spec = self.p.specs[(p >> SPEC) as usize];
            for k in [spec.wide, spec.exact] {
                if let Some(Shown::Scalar(h)) = (k as usize).checked_sub(1).map(|j| self.held[base + j]) {
                    let v = self.take(h);
                    let max = self.constant(Ty::Usize, 65535);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Le, ty: Ty::Usize, a: v, b: max });
                    self.check_text(ok, "Formatting argument out of range", pos);
                }
            }
        }
        // rustc folds plain string and integer literals into adjacent
        // literal text. A writer can fail on any individual write_str.
        let mut pending = false;
        for i in end..end + n.c as usize {
            let p = self.p.extra[i];
            if p & PIECE != 0 {
                self.say(out, p & !PIECE);
                pending = true;
                continue
            }
            let k = (p & ((1 << SPEC) - 1)) as usize;
            let arg = self.p.extra[n.a as usize + k];
            let spec = self.p.specs[(p >> SPEC) as usize];
            if let Some(parts) = parts {
                if spec.is_plain() && self.is_part_of_text(arg) {
                    self.show(out, self.held[base + k], self.ty(arg), How { spec, ..How::plain(false) });
                    pending = true;
                    continue
                }
                if pending { self.save_piece(parts, out, 0, None, None); pending = false }
            }
            let (what, t) = if self.sigs.has_ref_impl(Known::Display, self.tt.tests) || self.sigs.has_ref_impl(Known::Debug, self.tt.tests) {
                let raw = self.c.ty(arg);
                let kind = if spec.debug { Known::Debug } else { Known::Display };
                if self.tt.is_ref(raw) && self.has_own(raw, kind) {
                    (self.held[base + k], raw)
                } else if self.tt.is_ref(raw) && (self.has_own(raw, Known::Display) || self.has_own(raw, Known::Debug)) {
                    let Shown::Place(p) = self.held[base + k] else { unreachable!() };
                    self.shown_at(p, raw, spec.debug)
                } else {
                    (self.held[base + k], self.ty(arg))
                }
            } else {
                (self.held[base + k], self.ty(arg))
            };
            let [wide, exact] = [spec.wide, spec.exact].map(|k| match (k as usize).checked_sub(1).map(|i| self.held[base + i]) { Some(Shown::Scalar(h)) => Some(h), _ => None });
            let how = How { spec, wide, exact, ..How::plain(false) };
            if let Some(parts) = parts && let Shown::Place(p) = what && !self.tt.is_unsized(t)
                && let Some(way) = self.own_way(t, &spec) && let Some(method) = self.function_of(way, "fmt", &[t]) {
                let p = self.in_memory(p, t);
                let p = self.stable(p, CF);
                let f = self.formatter(out, how);
                self.save_piece(parts, out, 0, Some((p, method, f)), None);
                continue
            }
            let Some(parts) = parts else { self.show(out, what, t, how); continue };
            // One that is derived calls those of the program that are in it, at the same time as these.
            // So do all where the pieces can be seen.
            let fault = self.tt.kind(t) == Some(Kind::Fault);
            let apart = t >= PRIMS && !self.is_text(t) && !fault && self.sees_pieces();
            if spec.debug && (apart || self.tt.custom(&self.c.vars, t, Known::Debug)) && let Some((p, method)) = self.derived_way(what, t) {
                let f = self.formatter(out, how);
                self.save_piece(parts, out, 0, Some((p, method, f)), None);
                continue
            }
            // Whoever writes it in their own way gets the padding sign by sign, as from rustc.
            let number = is_float_ty(t) || is_int_ty(t);
            let single = number || t == BOOL || t == UNIT || (t == CHAR || self.is_text(t) || self.tt.kind(t) == Some(Kind::Fault)) && !spec.debug;
            let is_wide = single && (spec.width > 0 || wide.is_some()) && !(number && spec.zero);
            let room = is_wide.then(|| self.formatter(out, how));
            self.show(out, what, t, if is_wide { How { spec: Spec { width: 0, ..spec }, wide: None, ..how } } else { how });
            let is_exact = exact.is_some() || spec.digits.is_some();
            let kind = if is_float_ty(t) { if is_exact { 3 } else { 2 } } else if number { 1 }
                else if spec.debug && (t == CHAR || self.is_text(t)) { 32 } else if fault && spec.debug { 17 } else if !single { 0 } else if t == CHAR && !is_wide && !is_exact { 8 } else { 16 };
            let zeros = number && spec.zero && (spec.width > 0 || wide.is_some());
            let prefix = kind == 1 && spec.alternate;
            self.save_piece(parts, out, kind + if zeros { 4 } else { 0 } + if prefix { 64 } else { 0 }, None, room)
        }
        if pending && let Some(parts) = parts { self.save_piece(parts, out, 0, None, None) }
    }
    /// The function of `Debug` for a value without one of its own, and where that value is.
    fn derived_way(&mut self, what: Shown, t: Tv) -> Option<(Place, SymId)> {
        match what {
            Shown::Place(p) if !self.tt.is_unsized(t) => {
                let method = self.function_of("Debug", "fmt", &[t])?;
                let p = self.in_memory(p, t);
                Some((self.stable(p, CF), method))
            }
            // The words of a reference to it are there.
            Shown::Place(p) => {
                let of = self.tt.def(Kind::Ref, t, 0);
                let method = self.function_of("Debug", "fmt", &[of])?;
                let p = self.in_memory(p, of);
                Some((self.stable(p, CF), method))
            }
            Shown::List(v) => {
                let elem = self.c.vars.settle(self.tt.get(t)?.elem);
                let list = self.tt.def(Kind::Slice, elem, 0);
                let of = self.tt.def(Kind::Ref, list, 0);
                let method = self.function_of("Debug", "fmt", &[of])?;
                let (p, words) = (self.new_slot(of), self.both(v));
                for (i, w) in words.into_iter().enumerate() { self.set_word(p, i as u32, w) }
                Some((p, method))
            }
            _ => None,
        }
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
    pub(super) fn show(&mut self, out: Place, what: Shown, t: Tv, how: How) {
        if let Some(f) = how.by { return self.show_by(f, what, t, how) }
        if self.needs_formatter(t, how) {
            let failed = if self.fail.is_none() { let l = self.label(); self.fail = Some(l); Some(l) } else { None };
            let f = self.formatter(out, how);
            self.show_by(f, what, t, How { fresh: self.spec_flags == 0, spec: Spec { radix: how.spec.radix, ..How::by(f, how.spec.debug).spec }, ..How::by(f, how.spec.debug) });
            if let Some(failed) = failed { self.fail = None; self.if_jumped(failed, REFUSED) }
            return;
        }
        let f = how.spec;
        let (is_wide, is_exact) = (f.width > 0 || how.wide.is_some(), f.digits.is_some() || how.exact.is_some());
        let number = t < PRIMS && !matches!(t, UNIT | BOOL | CHAR);
        // These write their quotes and what is between them without regard to a width.
        let quoted = f.debug && (t == CHAR || self.is_text(t));
        let fault = self.tt.kind(t) == Some(Kind::Fault);
        let single = !quoted && (t < PRIMS || self.is_text(t) || fault && !f.debug);
        let shorten = !number && is_exact;
        let start = if single && (is_wide || f.plus && number || shorten) { let n = self.word(out, 2); Some(self.keep_as(n, Ty::Usize)) } else { None };
        match what {
            Shown::Nothing => self.say_text(out, "()"),
            Shown::Scalar(h) => {
                let v = self.take(h);
                self.show_scalar(out, v, t, how);
            }
            Shown::List(v) if self.is_text(t) => { let v = self.both(v); self.put(if f.debug { f::put_debug } else { f::put }, out, &v) }
            Shown::List(v) => return self.show_list(out, v, t, how),
            Shown::Place(p) if self.tt.kind(t) == Some(Kind::Array) => { let v = self.view_at(p, t); return self.show_list(out, v, t, how) }
            Shown::Place(p) if fault => {
                let args = [self.load(p, Ty::U8), self.constant(Ty::Usize, (t - FAULT) as u64), self.constant(Ty::Bool, f.debug as u64)];
                self.put(f::put_fault, out, &args);
            }
            Shown::Place(p) if is_128_ty(t) => { let (lo, hi) = self.load128(p); self.show_128(out, lo, hi, t, how); }
            Shown::Place(p) => return self.show_struct(out, p, t, how),
        }
        let Some(start) = start else { return };
        let width = how.wide.unwrap_or(Held::Num(f.width as u64));
        if shorten { let args = [self.take(start), self.take(how.exact.unwrap_or(Held::Num(f.digits.unwrap_or(0) as u64)))]; self.put(f::shorten, out, &args) }
        if f.plus && number { let start = self.take(start); self.put(f::put_plus, out, &[start]) }
        if !is_wide { return }
        if f.zero && number {
            let prefix = if matches!(f.radix, b'x' | b'X' | b'o' | b'b') && f.alternate { 2 } else { 0 };
            let args = [self.take(start), self.take(width), self.constant(Ty::Usize, prefix)];
            return self.put(f::zeros, out, &args);
        }
        let side = match f.align { b'<' => 0, b'^' => 1, b'>' => 2, _ => 2 * number as u64 };
        let args = [self.take(start), self.take(width), self.constant(Ty::U32, f.fill.unwrap_or(' ') as u64), self.constant(Ty::U32, side)];
        self.put(f::pad, out, &args);
    }

    fn show_scalar(&mut self, out: Place, v: Value, t: Tv, how: How) {
        let f = how.spec;
        let ty = machine(t);
        let wide = |l: &mut Self, from: Ty, a: Value, to: Ty| if from == to { a } else { l.emit(Inst::Cast { from, to, a }) };
        match t {
            BOOL => self.put(f::put_bool, out, &[v]),
            CHAR => self.put(if f.debug { f::put_debug_char } else { f::put_char }, out, &[v]),
            _ if matches!(f.radix, b'e' | b'E') => {
                let (has_prec, prec) = match (how.exact, f.digits) {
                    (Some(h), _) => (self.constant(Ty::Bool, 1), self.take(h)),
                    (None, Some(d)) => (self.constant(Ty::Bool, 1), self.constant(Ty::Usize, d as u64)),
                    (None, None) => (self.constant(Ty::Bool, 0), self.constant(Ty::Usize, 0)),
                };
                let upper = self.constant(Ty::Bool, (f.radix == b'E') as u64);
                if t == F64 {
                    self.put(f::put_f64_exp, out, &[v, has_prec, prec, upper]);
                } else if t == F32 {
                    self.put(f::put_f32_exp, out, &[v, has_prec, prec, upper]);
                } else {
                    let (put, to) = if ty.is_signed() { (f::put_i64_exp, Ty::I64) } else { (f::put_u64_exp, Ty::U64) };
                    let v = wide(self, ty, v, to);
                    self.put(put, out, &[v, has_prec, prec, upper]);
                }
            }
            F64 | F32 if let Some(n) = how.exact => { let v = wide(self, ty, v, Ty::F64); let n = self.take(n); self.put(f::put_fixed, out, &[v, n]) }
            F64 | F32 => match f.digits {
                Some(digits) => {
                    let v = wide(self, ty, v, Ty::F64);
                    let room = self.constant(Ty::Usize, (pon_ir::FORMAT_ROOM + digits) as u64);
                    self.put(f::room, out, &[room]);
                    let (at, len) = (self.word(out, 0), self.word(out, 2));
                    let buf = self.plain(BinOp::Add, Ty::Usize, at, len);
                    let n = self.emit(Inst::FormatFixed { a: v, digits, buf });
                    let len = self.plain(BinOp::Add, Ty::Usize, len, n);
                    self.set_word(out, 2, len);
                }
                None => self.put(if t == F32 { if f.debug { f::put_f32_debug } else { f::put_f32 } } else if f.debug { f::put_f64_debug } else { f::put_f64 }, out, &[v]),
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

    fn show_128(&mut self, out: Place, lo: Value, hi: Value, t: Tv, how: How) {
        let f = how.spec;
        if matches!(f.radix, b'e' | b'E') {
            let (has_prec, prec) = match (how.exact, f.digits) {
                (Some(h), _) => (self.constant(Ty::Bool, 1), self.take(h)),
                (None, Some(d)) => (self.constant(Ty::Bool, 1), self.constant(Ty::Usize, d as u64)),
                (None, None) => (self.constant(Ty::Bool, 0), self.constant(Ty::Usize, 0)),
            };
            let upper = self.constant(Ty::Bool, (f.radix == b'E') as u64);
            let callee = if t == I128 { f::put_i128_exp } else { f::put_u128_exp };
            return self.put(callee, out, &[lo, hi, has_prec, prec, upper]);
        }
        if f.radix != 0 {
            let (bits, ten) = match f.radix { b'x' => (4, b'a'), b'X' => (4, b'A'), b'o' => (3, 0), _ => (1, 0) };
            let args = [lo, hi, self.constant(Ty::U64, bits), self.constant(Ty::U32, ten as u64), self.constant(Ty::Bool, f.alternate as u64)];
            return self.put(f::put_radix128, out, &args);
        }
        self.put(if t == I128 { f::put_i128 } else { f::put_u128 }, out, &[lo, hi]);
    }

    fn show_list(&mut self, out: Place, v: View, t: Tv, f: How) {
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
    pub(super) fn show_at(&mut self, out: Place, p: Place, t: Tv, f: How) {
        let (what, t) = self.shown_at(p, t, f.spec.debug);
        self.show(out, what, t, f)
    }
    /// The value of type `t` at `p`, or what it leads to, to be looked at.
    fn shown_at(&mut self, p: Place, t: Tv, debug: bool) -> (Shown, Tv) {
        let what = match self.tt.kind(t) {
            None if t == UNIT => Shown::Nothing,
            None if is_single(t) => { let v = self.load(p, machine(t)); Shown::Scalar(self.keep_as(v, machine(t))) }
            None | Some(Kind::Fault | Kind::Tuple | Kind::Option | Kind::Result) => Shown::Place(p),
            Some(Kind::Ref | Kind::RefMut) => {
                let k = if debug { Known::Debug } else { Known::Display };
                if self.has_own(t, k) { return (Shown::Place(p), t) }
                let inner = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
                if !self.is_wide(t) { let p = self.led(p, t); let p = self.stable(p, CF); return self.shown_at(p, inner, debug) }
                if self.tt.as_struct(inner).is_some() { return (Shown::Place(p), inner) }
                let v = self.words_at(p);
                let v = Shown::List(self.steady(v, CF));
                return (v, inner);
            }
            Some(_) => { let v = self.view_at(p, t); Shown::List(self.steady(v, CF)) }
        };
        (what, t)
    }
    fn show_struct(&mut self, out: Place, p: Place, t: Tv, f: How) {
        if self.tt.as_struct(t).is_none() { return self.debug_fields(out, p, t, f) }
        let callee = self.helper_of(t, Helper::Debug);
        let p = self.in_memory(p, t);
        let p = self.address(p);
        self.put(callee, out, &[p]);
    }
    /// Append a struct, enum, tuple or the like as `{:?}` does.
    pub(super) fn debug_fields(&mut self, out: Place, p: Place, t: Tv, f: How) {
        let shape = self.shape(t);
        if let Coding::One(way) = shape.coding { return self.show_way(out, p, t, way as usize, f) }
        let done = self.label();
        let labels: Vec<Label> = shape.ways.iter().map(|_| self.label()).collect();
        let cases = labels.iter().enumerate().map(|(i, l)| (i as i128, i as i128, *l)).collect();
        self.branch_ways(p, &shape, cases);
        for (way, label) in labels.into_iter().enumerate() {
            self.place_label(label);
            self.show_way(out, p, t, way, f);
            self.jump(done);
        }
        self.place_label(done);
    }
    fn show_way(&mut self, out: Place, p: Place, t: Tv, way: usize, f: How) {
        self.tt.touch_parts(t);
        let (first, count) = self.shape(t).ways[way];
        let (mut text, named) = match self.tt.as_struct(t) {
            Some(s) => match self.tt.variants_of(s).get(way) {
                Some(v) => (v.name.to_string(), v.form == Form::Named),
                None => (crate::modules::short(self.sigs.name(s.sym)).to_string(), matches!(self.sigs.signature(s.sym), Some(Sig::Struct(s)) if s.form == Form::Named)),
            },
            None => (match (self.tt.kind(t), way) {
                (Some(Kind::Option), 0) => "None", (Some(Kind::Option), _) => "Some",
                (Some(Kind::Result), 0) => "Ok", (Some(Kind::Result), _) => "Err",
                _ => "",
            }.to_string(), false),
        };
        if let Some(by) = f.by {
            let name = self.p.strs.len() as u32;
            self.p.strs.push(text);
            self.word_by(by, name);
            let custom = count > 0 && (self.sees_pieces() || self.tt.custom(&self.c.vars, t, Known::Debug));
            let room = self.room_for_part(custom);
            for i in 0..count {
                let (p, ty) = self.field(p, t, first + i);
                let args = [self.constant(Ty::Bool, (i == 0) as u64), self.constant(Ty::U32, 1 + named as u64)];
                let (by, part) = self.part_begins(by, args, room);
                if named {
                    let mut text = self.tt.as_struct(t).map_or("", |s| self.tt.fields_of(s)[(first + i) as usize].name).to_string();
                    let apart = self.sees_pieces();
                    if !apart { text += ": " }
                    self.p.strs.push(text);
                    self.word_by(by, self.p.strs.len() as u32 - 1);
                    if apart { let s = self.string(": "); self.word_by(by, s) }
                }
                self.show_at(out, p, self.c.vars.settle(ty), How { by: Some(by), ..f });
                self.part_ends(by, part);
            }
            if count > 0 {
                let args = [self.constant(Ty::U32, 1 + named as u64), self.constant(Ty::Bool, (count == 1 && self.tt.kind(t) == Some(Kind::Tuple)) as u64)];
                if self.sees_pieces() {
                    let args = vec![self.emit(Inst::Get(by)), args[0], args[1]];
                    let failed = self.run_std("fmt_items_done", args, Ty::Bool);
                    self.unless_failed(failed)
                } else { self.run_by(f::items_done, by, &args, Ty::Unit); }
            }
            return;
        }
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

    // -------------------------------------------- Formatters

    /// Does this take a `Formatter`, because a `fmt` that the program gives needs one, or `{:#?}`, or a
    /// format for the fields of a struct? The rest is simple enough to be written right here.
    fn needs_formatter(&self, t: Tv, how: How) -> bool {
        if t < PRIMS || self.is_text(t) { return false }
        if !how.spec.debug { return self.tt.kind(t) != Some(Kind::Fault) }
        let plain = how.spec.is_debug() && how.wide.is_none() && how.exact.is_none();
        how.spec.alternate || !plain && self.tt.any(&self.c.vars, t, &|t| self.tt.as_struct(t).is_some()) || self.tt.custom(&self.c.vars, t, Known::Debug)
    }
    /// Make a `Formatter` that writes to `out`. Gives the local with its address.
    fn formatter(&mut self, out: Place, how: How) -> Local {
        let f = how.spec;
        self.slots.push(Slot { size: 40, align: 8 });
        let at = Place::Slot(SlotId(self.slots.len() as u32 - 1), 0);
        let mut flags = self.spec_flags | f.plus as u64 | (f.zero as u64) << 1 | (f.alternate as u64) << 2;
        if f.width > 0 || how.wide.is_some() { flags |= 8 }
        if f.digits.is_some() || how.exact.is_some() { flags |= 16 }
        if f.debug { flags |= match f.radix { b'x' => 2048, b'X' => 4096, _ => 0 } }
        flags |= match f.align { b'<' => 32, b'^' => 64, b'>' => 128, _ => 0 };
        let words = [self.address(out), self.constant(Ty::Usize, flags), self.constant(Ty::Usize, f.fill.unwrap_or(' ') as u64),
            self.take(how.wide.unwrap_or(Held::Num(f.width as u64))), self.take(how.exact.unwrap_or(Held::Num(f.digits.unwrap_or(0) as u64)))];
        for (i, v) in words.into_iter().enumerate() { self.set_word(at, i as u32, v) }
        let (local, v) = (self.new_local(Ty::Usize), self.address(at));
        self.emit(Inst::Set(local, v));
        local
    }
    /// Call a function of the library whose first argument is a `Formatter`.
    fn run_by(&mut self, callee: SymId, f: Local, args: &[Value], ret: Ty) -> Value {
        let list = std::iter::once(self.emit(Inst::Get(f))).chain(args.iter().copied()).collect();
        self.run(callee, list, ret)
    }
    fn put_by(&mut self, f: Local, s: u32) {
        let args = [self.emit(Inst::StrAddr(s)), self.constant(Ty::Usize, self.p.strs[s as usize].len() as u64)];
        self.run_by(f::fmt_put, f, &args, Ty::Unit);
    }
    fn sees_pieces(&self) -> bool { self.sigs.sees_pieces(self.tt.tests) }
    /// A word of a derived `Debug`, which is a piece of its own for those who can see that.
    fn word_by(&mut self, f: Local, s: u32) {
        self.put_by(f, s);
        if !self.sees_pieces() { return }
        let at = self.emit(Inst::Get(f));
        let flags = self.word(Place::Val(at, 0), 1);
        self.apart(f, 16, flags)
    }
    /// What `f` has got is what `fmt_piece` in std.pon calls `kind`.
    fn apart(&mut self, f: Local, kind: u64, flags: Value) {
        let args = vec![self.emit(Inst::Get(f)), self.constant(Ty::Usize, kind), flags];
        let failed = self.run_std("fmt_apart", args, Ty::Bool);
        self.unless_failed(failed)
    }
    /// Write a value of type `t` as a `Formatter` says. If that fails, this goes to `fail`.
    fn show_by(&mut self, f: Local, what: Shown, t: Tv, how: How) {
        let quoted = how.spec.debug && (t == CHAR || self.is_text(t));
        let kind = match what {
            _ if !self.sees_pieces() => None,
            _ if quoted => Some(32),
            Shown::Nothing => Some(16),
            Shown::Scalar(_) => Some(if is_float_ty(t) { 2 } else if is_int_ty(t) { 1 } else if t == CHAR { 8 } else { 16 }),
            Shown::List(_) => self.is_text(t).then_some(16),
            Shown::Place(_) if is_128_ty(t) => Some(1),
            Shown::Place(_) => (self.tt.kind(t) == Some(Kind::Fault)).then_some(16 + how.spec.debug as u64),
        };
        let Some(kind) = kind else { return self.write_by(f, what, t, how) };
        let args = vec![self.emit(Inst::Get(f)), self.constant(Ty::Bool, (kind < 8) as u64)];
        let flags = self.run_std("fmt_alone", args, Ty::Usize);
        let flags = self.keep_as(flags, Ty::Usize);
        self.write_by(f, what, t, how);
        let flags = self.take(flags);
        self.apart(f, kind, flags)
    }
    fn write_by(&mut self, f: Local, what: Shown, t: Tv, how: How) {
        let debug = how.spec.debug;
        let k = if debug { Known::Debug } else { Known::Display };
        match what {
            Shown::Nothing => { let args = self.literal("()"); self.run_by(f::fmt_text, f, &args, Ty::Unit); }
            Shown::Scalar(h) => {
                let (v, is_debug) = (self.take(h), self.constant(Ty::Bool, debug as u64));
                let ty = machine(t);
                match t {
                    BOOL => self.run_by(f::fmt_bool, f, &[v], Ty::Unit),
                    CHAR => self.run_by(f::fmt_char, f, &[v, is_debug], Ty::Unit),
                    F64 => self.run_by(f::fmt_f64, f, &[v, is_debug], Ty::Unit),
                    F32 => self.run_by(f::fmt_f32, f, &[v, is_debug], Ty::Unit),
                    _ if debug => {
                        let same = match ty { Ty::I8 => Ty::U8, Ty::I16 => Ty::U16, Ty::I32 => Ty::U32, _ => ty };
                        let bits = if ty.is_signed() { if ty == same { v } else { self.emit(Inst::Cast { from: ty, to: same, a: v }) } } else { v };
                        let as_u64 = |l: &mut Self, from: Ty, a: Value| if from == Ty::U64 { a } else { l.emit(Inst::Cast { from, to: Ty::U64, a }) };
                        let (bits, v) = (as_u64(self, same, bits), as_u64(self, ty, v));
                        let is_signed = self.constant(Ty::Bool, ty.is_signed() as u64);
                        self.run_by(f::fmt_debug_int, f, &[v, bits, is_signed], Ty::Unit)
                    }
                    _ => {
                        let (callee, to) = if ty.is_signed() { (f::fmt_i64, Ty::I64) } else { (f::fmt_u64, Ty::U64) };
                        let v = if ty == to { v } else { self.emit(Inst::Cast { from: ty, to, a: v }) };
                        self.run_by(callee, f, &[v], Ty::Unit)
                    }
                };
            }
            Shown::List(v) if self.is_text(t) => { let v = self.both(v); self.run_by(if debug { f::fmt_quoted } else { f::fmt_text }, f, &v, Ty::Unit); }
            Shown::List(v) => self.list_by(f, v, t, how),
            Shown::Place(p) if is_128_ty(t) => {
                let (lo, hi) = self.load128(p);
                if debug {
                    let is_signed = self.constant(Ty::Bool, (t == I128) as u64);
                    self.run_by(f::fmt_debug_int128, f, &[lo, hi, is_signed], Ty::Unit);
                } else { self.run_by(if t == I128 { f::fmt_i128 } else { f::fmt_u128 }, f, &[lo, hi], Ty::Unit); }
            }
            Shown::Place(p) => match self.tt.kind(t) {
                Some(Kind::Array) => { let v = self.view_at(p, t); self.list_by(f, v, t, how) }
                Some(Kind::Fault) => {
                    let args = [self.load(p, Ty::U8), self.constant(Ty::Usize, (t - FAULT) as u64), self.constant(Ty::Bool, debug as u64)];
                    self.run_by(f::fmt_fault, f, &args, Ty::Unit);
                }
                _ if let Some(way) = self.own_way(t, &how.spec) => {
                    if !how.fresh {
                        self.ready(f);
                    }
                    let (r, ret) = self.ask_named(way, "fmt", t, &[p], Some(f));
                    let failed = self.second(r, ret);
                    self.unless_failed(failed);
                }
                None => {
                    let callee = self.helper_of(t, Helper::Shown);
                    let p = self.in_memory(p, t);
                    let p = self.address(p);
                    let failed = self.run_by(callee, f, &[p], Ty::Bool);
                    // It can only fail where the program itself has a say.
                    if self.sees_pieces() || self.tt.custom(&self.c.vars, t, k) { self.unless_failed(failed) }
                }
                Some(_) => self.debug_fields(Place::Zero, p, t, how),
            },
        }
    }
    fn unless_failed(&mut self, failed: Value) {
        let (Some(fail), ok) = (self.fail, self.label()) else { return };
        self.end(Term::Branch { cond: failed, then: fail, els: ok });
        self.place_label(ok);
    }
    fn list_by(&mut self, f: Local, v: View, t: Tv, how: How) {
        let elem = self.tt.get(t).map_or(UNIT, |d| self.c.vars.settle(d.elem));
        let e = self.layout(elem);
        let v = self.steady(v, CF);
        let custom = self.sees_pieces() || self.tt.custom(&self.c.vars, elem, Known::Debug);
        let room = self.room_for_part(custom);
        let open = self.string("[");
        self.word_by(f, open);
        self.each(Held::Num(0), self.held(v.len), |l, i| {
            let (a, b) = (l.emit(Inst::Get(i)), l.constant(Ty::Usize, 0));
            let args = [l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::Usize, a, b }), l.constant(Ty::U32, 0)];
            let (by, part) = l.part_begins(f, args, room);
            let p = l.at_index(v.at, i, e);
            let p = l.stable(p, CF);
            l.show_at(Place::Zero, p, elem, How { by: Some(by), ..how });
            l.part_ends(by, part);
        });
        let close = self.string("]");
        self.word_by(f, close);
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

    pub(super) fn assert_cmp(&mut self, id: u32, n: Node) {
        let (ok, bad) = (self.label(), self.label());
        if let Some(&(_, call)) = self.c.asserts.iter().find(|a| a.0 == id) { return self.assert_by_call(call, n, ok, bad) }
        let (s, t) = (self.ty(n.a), self.ty(n.b));
        // The values are shown if the assertion fails.
        let a = self.shown(n.a, self.flags(n.b) | CF);
        let b = self.shown(n.b, CF);
        let cond = match (a, b) {
            (Shown::Scalar(x), Shown::Scalar(y)) => {
                let (a, b) = (self.take(x), self.take(y));
                self.emit(Inst::Cmp { op: CMPS[(n.op - CMP) as usize], ty: machine(s), a, b })
            }
            _ => self.same_values(n.op, a, s, b, t, false),
        };
        // A reference that became a raw pointer is shown as what it leads to.
        let right = self.p.nodes[n.b as usize];
        let of = if right.kind == K::Raw && right.op == special::PTR_CAST { self.tt.get(self.c.ty(self.p.extra[right.b as usize])).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)) } else { None };
        let right = match (of, b) {
            (Some(d), Shown::Place(p)) => {
                let at = self.load(p, Ty::Usize);
                let l = self.new_local(Ty::Usize);
                self.emit(Inst::Set(l, at));
                self.shown_at(Place::Ptr(l, 0), self.c.vars.settle(d.elem), true)
            }
            _ => (b, t),
        };
        self.end(Term::Branch { cond, then: ok, els: bad });
        self.assert_sides([(a, s), right], n, ok, bad)
    }
    fn assert_sides(&mut self, sides: [(Shown, Tv); 2], n: Node, ok: Label, bad: Label) {
        let (equal, pos) = (n.op == CMP, self.pos_of(n));
        if n.c == NONE { self.later(bad, Rest::Unequal(Box::new(sides), equal, pos)) } else {
            self.place_label(bad);
            let (base, floor) = self.scope();
            self.unequal(sides, equal, n.c, pos);
            self.drops.truncate(base);
            self.floor = floor;
        }
        self.place_label(ok);
    }
    /// The same if a function of a trait compares them, to which both operands are references.
    fn assert_by_call(&mut self, call: u32, n: Node, ok: Label, bad: Label) {
        let sides = [n.a, n.b].map(|e| {
            let t = self.tt.get(self.c.ty(e)).map_or(UNIT, |d| self.c.vars.settle(d.elem));
            let t = if self.c.ty(e) == REF_STR { STR } else { t };
            if self.is_wide(self.c.ty(e)) { let v = self.view(e); return (Ok(self.steady(v, CF)), t) }
            let p = self.place(e, true);
            let p = self.in_memory(p, t);
            (Err(self.stable(p, CF)), t)
        });
        let mut args = vec![];
        for (s, _) in sides { match s { Ok(v) => args.extend(self.both(v)), Err(p) => args.push(self.address(p)) } }
        let v = self.run(SymId(self.p.nodes[call as usize].a), args, Ty::Bool);
        let cond = if n.op == CMP { v } else { self.emit(Inst::Not { ty: Ty::Bool, a: v }) };
        self.end(Term::Branch { cond, then: ok, els: bad });
        self.place_label(bad);
        // What is shown is at places that are still there.
        let sides = sides.map(|(s, t)| match s { Ok(v) => (Shown::List(v), t), Err(p) => self.shown_at(p, t, true) });
        let on = self.label();
        self.jump(on);
        self.assert_sides(sides, n, ok, on)
    }
    /// Panic because of two values. `message` is a Print that says more, or NONE.
    pub(super) fn unequal(&mut self, sides: [(Shown, Tv); 2], equal: bool, message: u32, pos: Pos) {
        let out = self.new_slot(STRING);
        let ty = |t: Tv| if is_single(t) && t != CHAR { machine(t) } else { Ty::Unit };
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
        let own = sides.iter().any(|(_, t)| self.own_debug(*t)) || message.is_some_and(|(m, _)| !self.direct_fmt_safe(m));
        self.message(own, pos, |l| {
            if let Some((m, base)) = message {
                l.say_text(out, ": ");
                l.pieces(m, out, base);
            }
            for ((what, t), name) in sides.into_iter().zip(["\n  left: ", "\n right: "]) {
                l.say_text(out, name);
                l.show(out, what, t, DEBUG);
            }
        });
        self.panic_with(out, pos);
    }
}
