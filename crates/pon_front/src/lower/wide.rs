//! 128-bit integer lowering (`i128` and `u128`) as two `Ty::U64` scalars `(lo, hi)`.
use super::*;

/// If `sym` is a `std.pon` integer method that gets a caller-site panic guard during
/// lowering (introducing control flow), return its method name.
pub(crate) fn guarded_std_int(sigs: &Sigs, sym: SymId) -> Option<&str> {
    let of = match sigs.made_from(sym).as_deref() {
        Some(Made::Copy { of, .. }) => *of,
        Some(_) => return None,
        None => sym,
    };
    if !is_std(of) { return None }
    let (ty, method) = sigs.name(of).split_once("::")?;
    let signed = matches!(ty, "i8" | "i16" | "i32" | "i64" | "i128" | "isize");
    let unsigned = matches!(ty, "u8" | "u16" | "u32" | "u64" | "u128" | "usize");
    if !signed && !unsigned { return None }
    match method {
        "isqrt" if signed => Some(method),
        "ilog2" | "ilog10" | "next_power_of_two" | "div_ceil" | "div_euclid"
        | "wrapping_div" | "wrapping_rem" | "overflowing_div" | "overflowing_rem"
        | "overflowing_div_euclid" | "overflowing_rem_euclid" | "saturating_div"
        | "next_multiple_of" | "ilog" => Some(method),
        _ => None,
    }
}

impl Lower<'_, '_, '_> {
    /// Load `(lo, hi)` from a 128-bit place.
    pub(super) fn load128(&mut self, p: Place) -> (Value, Value) {
        (self.load(Self::part(p, 0, 0), Ty::U64), self.load(Self::part(p, 8, 1), Ty::U64))
    }
    /// Store `(lo, hi)` into a 128-bit place.
    pub(super) fn store128(&mut self, p: Place, lo: Value, hi: Value) {
        self.store(Self::part(p, 0, 0), Ty::U64, lo);
        self.store(Self::part(p, 8, 1), Ty::U64, hi);
    }
    /// Deliver `(lo, hi)` to `to` as a 128-bit value of type `t`.
    pub(super) fn deliver128(&mut self, lo: Value, hi: Value, t: Tv, to: To) -> Value {
        if to == To::Nowhere || self.dead { return NO_VALUE }
        let p = self.target(to, t);
        self.store128(p, lo, hi);
        self.landed(p, t, to);
        NO_VALUE
    }
    /// Evaluate a 128-bit expression into a fresh local pair and return its place.
    pub(super) fn eval128(&mut self, id: u32) -> Place {
        let t = self.ty(id);
        let p = self.new_locals(t);
        if self.tt.is_ref(self.c.ty(id)) {
            let from = self.place(id, false);
            self.copy(from, p, t);
        } else {
            self.expr_into(id, p, t);
        }
        p
    }
    /// Constant `(lo, hi)`.
    pub(super) fn const128(&mut self, v: u128) -> (Value, Value) {
        (self.constant(Ty::U64, v as u64), self.constant(Ty::U64, (v >> 64) as u64))
    }
    #[cold]
    pub(super) fn lit128(&mut self, id: u32, n: Node, to: To) -> Value {
        let (lo, hi) = self.const128(self.p.lit_value(n));
        self.deliver128(lo, hi, self.ty(id), to)
    }
    #[cold]
    pub(super) fn not128(&mut self, id: u32, n: Node, to: To) -> Value {
        let ap = self.eval128(n.a);
        let (lo, hi) = self.load128(ap);
        let lo = self.emit(Inst::Not { ty: Ty::U64, a: lo });
        let hi = self.emit(Inst::Not { ty: Ty::U64, a: hi });
        self.deliver128(lo, hi, self.ty(id), to)
    }

    /// Emit caller-site panic guards for panicking `std.pon` integer methods so panic
    /// locations and messages match `rustc` instead of leaking `std.pon` positions.
    pub(super) fn guard_std_int_call(&mut self, callee: SymId, first_ty: Tv, several: bool, list: &mut [Value], at: u32) {
        if self.sigs.is_library() || !is_int_ty(first_ty) { return }
        let Some(method) = guarded_std_int(self.sigs, callee) else { return };
        let wide = is_128_ty(first_ty);
        let signed = if wide { first_ty == I128 } else { machine(first_ty).is_signed() };
        let arity = match method {
            "isqrt" | "ilog2" | "ilog10" | "next_power_of_two" => 1,
            _ => 2,
        };
        let base = several as usize;
        let stride = if wide { 2 } else { 1 };
        if list.len() != base + arity * stride { return }
        let pos = self.pos(at);
        let ty = if wide { Ty::U64 } else { machine(first_ty) };
        let mut saved = Vec::with_capacity(list.len());
        for (i, &v) in list.iter().enumerate() {
            saved.push(self.keep_as(v, if several && i == 0 { Ty::Usize } else { ty }));
        }
        if !wide {
            let get = |l: &mut Self, idx: usize| l.take(saved[base + idx]);
            match method {
                "div_ceil" | "wrapping_div" | "overflowing_div" | "overflowing_div_euclid" | "saturating_div" => {
                    let b = get(self, 1);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: z });
                    self.check_text(ok, "attempt to divide by zero", pos);
                }
                "div_euclid" => {
                    let b = get(self, 1);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: z });
                    self.check_text(ok, "attempt to divide by zero", pos);
                    if signed {
                        let (a, b) = (get(self, 0), get(self, 1));
                        let min = self.constant(ty, 1u64 << (ty.bits() - 1));
                        let neg1 = self.constant(ty, u64::MAX);
                        let e1 = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a, b: min });
                        let e2 = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: neg1 });
                        let ok = self.plain(BinOp::Or, Ty::Bool, e1, e2);
                        self.check_text(ok, "attempt to divide with overflow", pos);
                    }
                }
                "wrapping_rem" | "overflowing_rem" | "overflowing_rem_euclid" => {
                    let b = get(self, 1);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: z });
                    self.check_text(ok, "attempt to calculate the remainder with a divisor of zero", pos);
                }
                "next_multiple_of" => {
                    let b = get(self, 1);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ne, ty, a: b, b: z });
                    self.check_text(ok, "attempt to calculate the remainder with a divisor of zero", Pos::LIBRARY);
                    self.guard_checked(|l| {
                        let (a, b) = (get(l, 0), get(l, 1));
                        let r = l.plain(BinOp::Rem, ty, a, b);
                        let z = l.constant(ty, 0);
                        let r0 = l.emit(Inst::Cmp { op: CmpOp::Eq, ty, a: r, b: z });
                        let step = l.plain(BinOp::Sub, ty, b, r);
                        let sum = l.plain(BinOp::Add, ty, a, step);
                        let fits = l.emit(Inst::Cmp { op: CmpOp::Ge, ty, a: sum, b: a });
                        l.plain(BinOp::Or, Ty::Bool, r0, fits)
                    }, "attempt to add with overflow", Pos::LIBRARY);
                }
                "next_power_of_two" => {
                    self.guard_checked(|l| {
                        let a = get(l, 0);
                        let top = l.constant(ty, 1u64 << (ty.bits() - 1));
                        l.emit(Inst::Cmp { op: CmpOp::Le, ty, a, b: top })
                    }, "attempt to add with overflow", Pos::LIBRARY);
                }
                "isqrt" => {
                    let a = get(self, 0);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a, b: z });
                    self.check_text(ok, "argument of integer square root cannot be negative", pos);
                }
                "ilog2" | "ilog10" => {
                    let a = get(self, 0);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Gt, ty, a, b: z });
                    self.check_text(ok, "argument of integer logarithm must be positive", pos);
                }
                "ilog" => {
                    let b = get(self, 1);
                    let two = self.constant(ty, 2);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Ge, ty, a: b, b: two });
                    self.check_text(ok, "base of integer logarithm must be at least 2", pos);
                    let a = get(self, 0);
                    let z = self.constant(ty, 0);
                    let ok = self.emit(Inst::Cmp { op: CmpOp::Gt, ty, a, b: z });
                    self.check_text(ok, "argument of integer logarithm must be positive", pos);
                }
                _ => {}
            }
        } else {
            let get128 = |l: &mut Self, idx: usize| (l.take(saved[base + idx * 2]), l.take(saved[base + idx * 2 + 1]));
            match method {
                "div_ceil" | "wrapping_div" | "overflowing_div" | "overflowing_div_euclid" | "saturating_div" => {
                    let b = get128(self, 1);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Ne, false, b, z);
                    self.check_text(ok, "attempt to divide by zero", pos);
                }
                "div_euclid" => {
                    let b = get128(self, 1);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Ne, false, b, z);
                    self.check_text(ok, "attempt to divide by zero", pos);
                    if signed {
                        let (a, b) = (get128(self, 0), get128(self, 1));
                        let min = self.const128(1u128 << 127);
                        let neg1 = self.const128(u128::MAX);
                        let e1 = self.cmp128(CmpOp::Ne, false, a, min);
                        let e2 = self.cmp128(CmpOp::Ne, false, b, neg1);
                        let ok = self.plain(BinOp::Or, Ty::Bool, e1, e2);
                        self.check_text(ok, "attempt to divide with overflow", pos);
                    }
                }
                "wrapping_rem" | "overflowing_rem" | "overflowing_rem_euclid" => {
                    let b = get128(self, 1);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Ne, false, b, z);
                    self.check_text(ok, "attempt to calculate the remainder with a divisor of zero", pos);
                }
                "next_multiple_of" => {
                    let b = get128(self, 1);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Ne, false, b, z);
                    self.check_text(ok, "attempt to calculate the remainder with a divisor of zero", Pos::LIBRARY);
                    self.guard_checked(|l| {
                        let (a, b) = (get128(l, 0), get128(l, 1));
                        let r = l.divrem128(false, false, a, b, Pos::LIBRARY);
                        let (a, b) = (get128(l, 0), get128(l, 1));
                        let z = l.const128(0);
                        let r0 = l.cmp128(CmpOp::Eq, false, r, z);
                        let step = l.sub128_wrap(b, r);
                        let (_, fits) = l.exact128(BinOp::Add, false, a, step);
                        l.plain(BinOp::Or, Ty::Bool, r0, fits)
                    }, "attempt to add with overflow", Pos::LIBRARY);
                }
                "next_power_of_two" => {
                    self.guard_checked(|l| {
                        let a = get128(l, 0);
                        let top = l.const128(1u128 << 127);
                        l.cmp128(CmpOp::Le, false, a, top)
                    }, "attempt to add with overflow", Pos::LIBRARY);
                }
                "isqrt" => {
                    let a = get128(self, 0);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Ge, true, a, z);
                    self.check_text(ok, "argument of integer square root cannot be negative", pos);
                }
                "ilog2" | "ilog10" => {
                    let a = get128(self, 0);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Gt, signed, a, z);
                    self.check_text(ok, "argument of integer logarithm must be positive", pos);
                }
                "ilog" => {
                    let b = get128(self, 1);
                    let two = self.const128(2);
                    let ok = self.cmp128(CmpOp::Ge, signed, b, two);
                    self.check_text(ok, "base of integer logarithm must be at least 2", pos);
                    let a = get128(self, 0);
                    let z = self.const128(0);
                    let ok = self.cmp128(CmpOp::Gt, signed, a, z);
                    self.check_text(ok, "argument of integer logarithm must be positive", pos);
                }
                _ => {}
            }
        }
        for (slot, &h) in list.iter_mut().zip(&saved) { *slot = self.take(h); }
    }

    /// Wrapping 128-bit addition `(a_lo, a_hi) + (b_lo, b_hi)`.
    /// Emits `(a_hi + b_hi) + ((a_lo + b_lo) < a_lo) as u64` so `pon_emit` fuses `adds`/`adc`.
    pub(super) fn add128_wrap(&mut self, a: (Value, Value), b: (Value, Value)) -> (Value, Value) {
        let lo = self.plain(BinOp::Add, Ty::U64, a.0, b.0);
        let c = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: lo, b: a.0 });
        let cu = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: c });
        let hi0 = self.plain(BinOp::Add, Ty::U64, a.1, b.1);
        let hi = self.plain(BinOp::Add, Ty::U64, hi0, cu);
        (lo, hi)
    }
    /// Wrapping 128-bit subtraction `(a_lo, a_hi) - (b_lo, b_hi)`.
    /// Emits `(a_hi - b_hi) - (a_lo < b_lo) as u64` so `pon_emit` fuses `subs`/`sbc`.
    pub(super) fn sub128_wrap(&mut self, a: (Value, Value), b: (Value, Value)) -> (Value, Value) {
        let lo = self.plain(BinOp::Sub, Ty::U64, a.0, b.0);
        let br = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: a.0, b: b.0 });
        let bru = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: br });
        let hi0 = self.plain(BinOp::Sub, Ty::U64, a.1, b.1);
        let hi = self.plain(BinOp::Sub, Ty::U64, hi0, bru);
        (lo, hi)
    }
    /// Wrapping 128-bit multiplication `(a_lo, a_hi) * (b_lo, b_hi)`.
    pub(super) fn mul128_wrap(&mut self, a: (Value, Value), b: (Value, Value)) -> (Value, Value) {
        let lo = self.plain(BinOp::Mul, Ty::U64, a.0, b.0);
        let mh = self.emit(Inst::MulHi { ty: Ty::U64, a: a.0, b: b.0 });
        let c1 = self.plain(BinOp::Mul, Ty::U64, a.0, b.1);
        let c2 = self.plain(BinOp::Mul, Ty::U64, a.1, b.0);
        let h1 = self.plain(BinOp::Add, Ty::U64, mh, c1);
        let hi = self.plain(BinOp::Add, Ty::U64, h1, c2);
        (lo, hi)
    }

    /// Exact 128-bit add/sub/mul returning `((lo, hi), ok: bool)`.
    pub(super) fn exact128(&mut self, op: BinOp, signed: bool, a: (Value, Value), b: (Value, Value)) -> ((Value, Value), Value) {
        match op {
            BinOp::Add => {
                let (lo, hi) = self.add128_wrap(a, b);
                let ok = if signed {
                    let x = self.plain(BinOp::Xor, Ty::U64, a.1, hi);
                    let y = self.plain(BinOp::Xor, Ty::U64, b.1, hi);
                    let both = self.plain(BinOp::And, Ty::U64, x, y);
                    let s = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: both });
                    let zero = self.constant(Ty::I64, 0);
                    self.emit(Inst::Cmp { op: CmpOp::Ge, ty: Ty::I64, a: s, b: zero })
                } else {
                    let c = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: lo, b: a.0 });
                    let cu = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::U64, a: c });
                    let hi0 = self.plain(BinOp::Add, Ty::U64, a.1, b.1);
                    let ok1 = self.emit(Inst::Cmp { op: CmpOp::Ge, ty: Ty::U64, a: hi0, b: a.1 });
                    let ok2 = self.emit(Inst::Cmp { op: CmpOp::Ge, ty: Ty::U64, a: hi, b: cu });
                    self.plain(BinOp::And, Ty::Bool, ok1, ok2)
                };
                ((lo, hi), ok)
            }
            BinOp::Sub => {
                let (lo, hi) = self.sub128_wrap(a, b);
                let ok = if signed {
                    let x = self.plain(BinOp::Xor, Ty::U64, a.1, b.1);
                    let y = self.plain(BinOp::Xor, Ty::U64, a.1, hi);
                    let both = self.plain(BinOp::And, Ty::U64, x, y);
                    let s = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: both });
                    let zero = self.constant(Ty::I64, 0);
                    self.emit(Inst::Cmp { op: CmpOp::Ge, ty: Ty::I64, a: s, b: zero })
                } else {
                    self.cmp128(CmpOp::Ge, false, a, b)
                };
                ((lo, hi), ok)
            }
            BinOp::Mul => {
                let res = self.mul128_wrap(a, b);
                let ok = self.run(if signed { f::i128_mul_fits } else { f::u128_mul_fits }, vec![a.0, a.1, b.0, b.1], Ty::Bool);
                (res, ok)
            }
            _ => unreachable!(),
        }
    }

    /// Guard an overflow check with `Inst::Checked` so `--release` wraps with zero overhead.
    fn guard_checked(&mut self, check: impl FnOnce(&mut Self) -> Value, msg: &'static str, pos: Pos) {
        let (do_check, go) = (self.label(), self.label());
        let cond = self.emit(Inst::Checked);
        self.end(Term::Branch { cond, then: do_check, els: go });
        self.place_label(do_check);
        let ok = check(self);
        self.check_text(ok, msg, pos);
        self.jump(go);
        self.place_label(go);
    }

    /// 128-bit comparison returning `Ty::Bool`.
    pub(super) fn cmp128(&mut self, op: CmpOp, signed: bool, a: (Value, Value), b: (Value, Value)) -> Value {
        match op {
            CmpOp::Eq => {
                let e1 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: a.0, b: b.0 });
                let e2 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: a.1, b: b.1 });
                self.plain(BinOp::And, Ty::Bool, e1, e2)
            }
            CmpOp::Ne => {
                let e1 = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U64, a: a.0, b: b.0 });
                let e2 = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U64, a: a.1, b: b.1 });
                self.plain(BinOp::Or, Ty::Bool, e1, e2)
            }
            _ => {
                let hi_ty = if signed { Ty::I64 } else { Ty::U64 };
                let (ah, bh) = if signed {
                    (self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: a.1 }),
                     self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: b.1 }))
                } else { (a.1, b.1) };
                let strict = match op { CmpOp::Lt | CmpOp::Le => CmpOp::Lt, _ => CmpOp::Gt };
                let hi_cmp = self.emit(Inst::Cmp { op: strict, ty: hi_ty, a: ah, b: bh });
                let hi_eq = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: a.1, b: b.1 });
                let lo_cmp = self.emit(Inst::Cmp { op, ty: Ty::U64, a: a.0, b: b.0 });
                let eq_lo = self.plain(BinOp::And, Ty::Bool, hi_eq, lo_cmp);
                self.plain(BinOp::Or, Ty::Bool, hi_cmp, eq_lo)
            }
        }
    }

    /// Order two 128-bit values as `i32` (`-1`, `0`, `1`).
    pub(super) fn order128(&mut self, a: (Value, Value), b: (Value, Value), signed: bool) -> Value {
        let lt = self.cmp128(CmpOp::Lt, signed, a, b);
        let gt = self.cmp128(CmpOp::Gt, signed, a, b);
        let less = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::I32, a: lt });
        let more = self.emit(Inst::Cast { from: Ty::Bool, to: Ty::I32, a: gt });
        self.plain(BinOp::Sub, Ty::I32, more, less)
    }

    /// Wrapping 128-bit shift (`s` is masked to `0..128` via `s & 127`).
    pub(super) fn shift128(&mut self, left: bool, signed: bool, a: (Value, Value), s: Value) -> (Value, Value) {
        let mask127 = self.constant(Ty::U64, 127);
        let s = self.plain(BinOp::And, Ty::U64, s, mask127);
        let (a_lo, a_hi, sv) = (self.keep_as(a.0, Ty::U64), self.keep_as(a.1, Ty::U64), self.keep_as(s, Ty::U64));
        let (r_lo, r_hi) = (self.new_local(Ty::U64), self.new_local(Ty::U64));
        let zero = self.constant(Ty::U64, 0);
        let is_zero = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: s, b: zero });
        let (l_zero, l_nz, l_small, l_big, done) = (self.label(), self.label(), self.label(), self.label(), self.label());
        self.end(Term::Branch { cond: is_zero, then: l_zero, els: l_nz });

        self.place_label(l_zero);
        let (lo0, hi0) = (self.take(a_lo), self.take(a_hi));
        self.emit(Inst::Set(r_lo, lo0));
        self.emit(Inst::Set(r_hi, hi0));
        self.jump(done);

        self.place_label(l_nz);
        let s = self.take(sv);
        let sixty4 = self.constant(Ty::U64, 64);
        let lt64 = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: s, b: sixty4 });
        self.end(Term::Branch { cond: lt64, then: l_small, els: l_big });

        // 1..=63
        self.place_label(l_small);
        let (lo, hi, s) = (self.take(a_lo), self.take(a_hi), self.take(sv));
        let sixty4 = self.constant(Ty::U64, 64);
        let inv = self.plain(BinOp::Sub, Ty::U64, sixty4, s);
        if left {
            let nlo = self.plain(BinOp::Shl, Ty::U64, lo, s);
            let h1 = self.plain(BinOp::Shl, Ty::U64, hi, s);
            let h2 = self.plain(BinOp::Shr, Ty::U64, lo, inv);
            let nhi = self.plain(BinOp::Or, Ty::U64, h1, h2);
            self.emit(Inst::Set(r_lo, nlo));
            self.emit(Inst::Set(r_hi, nhi));
        } else {
            let l1 = self.plain(BinOp::Shr, Ty::U64, lo, s);
            let l2 = self.plain(BinOp::Shl, Ty::U64, hi, inv);
            let nlo = self.plain(BinOp::Or, Ty::U64, l1, l2);
            let nhi = if signed {
                let hs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: hi });
                let hs = self.plain(BinOp::Shr, Ty::I64, hs, s);
                self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: hs })
            } else {
                self.plain(BinOp::Shr, Ty::U64, hi, s)
            };
            self.emit(Inst::Set(r_lo, nlo));
            self.emit(Inst::Set(r_hi, nhi));
        }
        self.jump(done);

        // 64..=127
        self.place_label(l_big);
        let (lo, hi, s) = (self.take(a_lo), self.take(a_hi), self.take(sv));
        let sixty4 = self.constant(Ty::U64, 64);
        let s64 = self.plain(BinOp::Sub, Ty::U64, s, sixty4);
        if left {
            let z = self.constant(Ty::U64, 0);
            let nhi = self.plain(BinOp::Shl, Ty::U64, lo, s64);
            self.emit(Inst::Set(r_lo, z));
            self.emit(Inst::Set(r_hi, nhi));
        } else if signed {
            let hs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: hi });
            let nlo = self.plain(BinOp::Shr, Ty::I64, hs, s64);
            let nlo = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: nlo });
            let s63 = self.constant(Ty::U64, 63);
            let sign = self.plain(BinOp::Shr, Ty::I64, hs, s63);
            let nhi = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: sign });
            self.emit(Inst::Set(r_lo, nlo));
            self.emit(Inst::Set(r_hi, nhi));
        } else {
            let z = self.constant(Ty::U64, 0);
            let nlo = self.plain(BinOp::Shr, Ty::U64, hi, s64);
            self.emit(Inst::Set(r_lo, nlo));
            self.emit(Inst::Set(r_hi, z));
        }
        self.jump(done);

        self.place_label(done);
        (self.emit(Inst::Get(r_lo)), self.emit(Inst::Get(r_hi)))
    }

    /// Evaluate a shift RHS (any integer type, including 128-bit) and return `(low_u64, fits_below_128)`.
    pub(super) fn shift_rhs_128(&mut self, id: u32, bits: u64) -> (Value, Value) {
        let bt = self.ty(id);
        if is_128_ty(bt) {
            let p = self.eval128(id);
            let (lo, hi) = self.load128(p);
            let limit = self.constant(Ty::U64, bits);
            let zero = self.constant(Ty::U64, 0);
            let ok_hi = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: hi, b: zero });
            let ok_lo = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: lo, b: limit });
            let ok = self.plain(BinOp::And, Ty::Bool, ok_hi, ok_lo);
            (lo, ok)
        } else {
            let v = self.expr(id, To::Value);
            let from = self.scalar(id);
            let u = if from == Ty::U64 { v } else { self.emit(Inst::Cast { from, to: Ty::U64, a: v }) };
            let limit = self.constant(Ty::U64, bits);
            let ok = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::U64, a: u, b: limit });
            (u, ok)
        }
    }

    /// Check div/rem traps (always active, even in `--release`), then call `u128_divrem` / `i128_divrem`.
    pub(super) fn divrem128(&mut self, is_div: bool, signed: bool, a: (Value, Value), b: (Value, Value), pos: Pos) -> (Value, Value) {
        let (a_lo, a_hi, b_lo, b_hi) = (
            self.keep_as(a.0, Ty::U64), self.keep_as(a.1, Ty::U64),
            self.keep_as(b.0, Ty::U64), self.keep_as(b.1, Ty::U64),
        );
        let (bl, bh) = (self.take(b_lo), self.take(b_hi));
        let b_or = self.plain(BinOp::Or, Ty::U64, bl, bh);
        let zero = self.constant(Ty::U64, 0);
        let nz = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U64, a: b_or, b: zero });
        self.check_text(nz, if is_div { "attempt to divide by zero" } else { "attempt to calculate the remainder with a divisor of zero" }, pos);
        if signed {
            let (al, ah, bl, bh) = (self.take(a_lo), self.take(a_hi), self.take(b_lo), self.take(b_hi));
            let zero = self.constant(Ty::U64, 0);
            let min_hi = self.constant(Ty::U64, 1u64 << 63);
            let all1 = self.constant(Ty::U64, u64::MAX);
            let a_min_lo = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: al, b: zero });
            let a_min_hi = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: ah, b: min_hi });
            let b_m1_lo = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: bl, b: all1 });
            let b_m1_hi = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: bh, b: all1 });
            let m1 = self.plain(BinOp::And, Ty::Bool, a_min_lo, a_min_hi);
            let m2 = self.plain(BinOp::And, Ty::Bool, b_m1_lo, b_m1_hi);
            let ov = self.plain(BinOp::And, Ty::Bool, m1, m2);
            let ok = self.emit(Inst::Not { ty: Ty::Bool, a: ov });
            self.check_text(ok, if is_div { "attempt to divide with overflow" } else { "attempt to calculate the remainder with overflow" }, pos);
        }
        self.slots.push(Slot { size: 32, align: 8 });
        let out = Place::Slot(SlotId(self.slots.len() as u32 - 1), 0);
        let args = vec![self.take(a_lo), self.take(a_hi), self.take(b_lo), self.take(b_hi), self.address(out)];
        self.run(if signed { f::i128_divrem } else { f::u128_divrem }, args, Ty::Unit);
        let off = if is_div { 0 } else { 16 };
        (self.load(Self::part(out, off, 0), Ty::U64), self.load(Self::part(out, off + 8, 0), Ty::U64))
    }

    /// Lower a 128-bit binary operation (returns `NO_VALUE` for 128-bit result written to `to`, or `Bool` for cmp).
    pub(super) fn binary128(&mut self, id: u32, to: To) -> Value {
        let n = self.p.nodes[id as usize];
        let t = self.ty(n.a);
        let signed = t == I128;
        let trap = !self.sigs.is_library();
        let pos = self.pos(n.start);
        if n.op == 8 || n.op == 9 {
            let ap = self.eval128(n.a);
            let (s, ok) = self.shift_rhs_128(n.b, 128);
            let (sv, okv) = (self.keep_as(s, Ty::U64), self.keep_as(ok, Ty::Bool));
            if trap {
                let msg = if n.op == 8 { "attempt to shift left with overflow" } else { "attempt to shift right with overflow" };
                self.guard_checked(|l| l.take(okv), msg, pos);
            }
            let a = self.load128(ap);
            let s = self.take(sv);
            let (lo, hi) = self.shift128(n.op == 8, signed, a, s);
            return self.deliver128(lo, hi, t, to);
        }
        let ap = self.eval128(n.a);
        let bp = self.eval128(n.b);
        let (a, b) = (self.load128(ap), self.load128(bp));
        if n.op >= CMP {
            let v = self.cmp128(CMPS[(n.op - CMP) as usize], signed, a, b);
            return self.finish(v, to);
        }
        let (lo, hi) = self.arith128(n.op, signed, a, b, trap, pos);
        self.deliver128(lo, hi, t, to)
    }

    /// Core 128-bit arithmetic given `(a_lo, a_hi)` and `(b_lo, b_hi)`.
    pub(super) fn arith128(&mut self, op: u8, signed: bool, a: (Value, Value), b: (Value, Value), trap: bool, pos: Pos) -> (Value, Value) {
        match op {
            0..=2 => {
                let bop = BIN[op as usize];
                let (al, ah, bl, bh) = (
                    self.keep_as(a.0, Ty::U64), self.keep_as(a.1, Ty::U64),
                    self.keep_as(b.0, Ty::U64), self.keep_as(b.1, Ty::U64),
                );
                if trap {
                    let msg = match op { 0 => "attempt to add with overflow", 1 => "attempt to subtract with overflow", _ => "attempt to multiply with overflow" };
                    self.guard_checked(|l| {
                        let a = (l.take(al), l.take(ah));
                        let b = (l.take(bl), l.take(bh));
                        if op == 2 {
                            l.run(if signed { f::i128_mul_fits } else { f::u128_mul_fits }, vec![a.0, a.1, b.0, b.1], Ty::Bool)
                        } else {
                            l.exact128(bop, signed, a, b).1
                        }
                    }, msg, pos);
                }
                let a = (self.take(al), self.take(ah));
                let b = (self.take(bl), self.take(bh));
                match op { 0 => self.add128_wrap(a, b), 1 => self.sub128_wrap(a, b), _ => self.mul128_wrap(a, b) }
            }
            3 | 4 => self.divrem128(op == 3, signed, a, b, pos),
            5 => (self.plain(BinOp::And, Ty::U64, a.0, b.0), self.plain(BinOp::And, Ty::U64, a.1, b.1)),
            6 => (self.plain(BinOp::Or, Ty::U64, a.0, b.0), self.plain(BinOp::Or, Ty::U64, a.1, b.1)),
            _ => (self.plain(BinOp::Xor, Ty::U64, a.0, b.0), self.plain(BinOp::Xor, Ty::U64, a.1, b.1)),
        }
    }

    /// Negate a 128-bit signed integer.
    pub(super) fn neg128(&mut self, n: Node, to: To) -> Value {
        let a = self.p.nodes[n.a as usize];
        if a.kind == K::Lit {
            let v = self.p.lit_value(a).wrapping_neg();
            let (lo, hi) = self.const128(v);
            return self.deliver128(lo, hi, I128, to);
        }
        let ap = self.eval128(n.a);
        let pos = self.pos(n.start);
        if !self.sigs.is_library() {
            self.guard_checked(|l| {
                let (lo, hi) = l.load128(ap);
                let zero = l.constant(Ty::U64, 0);
                let min_hi = l.constant(Ty::U64, 1u64 << 63);
                let e1 = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: lo, b: zero });
                let e2 = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: hi, b: min_hi });
                let is_min = l.plain(BinOp::And, Ty::Bool, e1, e2);
                l.emit(Inst::Not { ty: Ty::Bool, a: is_min })
            }, "attempt to negate with overflow", pos);
        }
        let (lo, hi) = self.load128(ap);
        let z = self.constant(Ty::U64, 0);
        let (rlo, rhi) = self.sub128_wrap((z, z), (lo, hi));
        self.deliver128(rlo, rhi, I128, to)
    }

    /// Lower a cast involving `i128` or `u128`.
    pub(super) fn cast128(&mut self, n: Node, to_ty: Tv, to: To) -> Value {
        let from_ty = self.ty(n.a);
        if is_128_ty(from_ty) && is_128_ty(to_ty) {
            let p = self.eval128(n.a);
            let (lo, hi) = self.load128(p);
            return self.deliver128(lo, hi, to_ty, to);
        }
        if is_128_ty(from_ty) {
            let p = self.eval128(n.a);
            let (lo, hi) = self.load128(p);
            let v = match to_ty {
                F64 => self.run(if from_ty == I128 { f::i128_to_f64 } else { f::u128_to_f64 }, vec![lo, hi], Ty::F64),
                F32 => self.run(if from_ty == I128 { f::i128_to_f32 } else { f::u128_to_f32 }, vec![lo, hi], Ty::F32),
                _ => {
                    let dst = machine(to_ty);
                    if dst == Ty::U64 { lo } else { self.emit(Inst::Cast { from: Ty::U64, to: dst, a: lo }) }
                }
            };
            return self.finish(v, to);
        }
        // Cast from single-scalar or enum into I128/U128.
        if from_ty >= STRUCT {
            let signed = self.tt.as_struct(from_ty).is_none_or(|s| machine(self.tt.numbers_of(s)).is_signed());
            let (lo, hi) = if signed {
                let v = self.number_of_variant_as(n, Ty::I64);
                let lo = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: v });
                let s63 = self.constant(Ty::U64, 63);
                let hi = self.plain(BinOp::Shr, Ty::I64, v, s63);
                let hi = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: hi });
                (lo, hi)
            } else {
                let lo = self.number_of_variant_as(n, Ty::U64);
                let hi = self.constant(Ty::U64, 0);
                (lo, hi)
            };
            return self.deliver128(lo, hi, to_ty, to);
        }
        let a = self.expr(n.a, To::Value);
        let from = self.scalar(n.a);
        if from.is_float() {
            let x = if from == Ty::F32 { self.emit(Inst::Cast { from: Ty::F32, to: Ty::F64, a }) } else { a };
            let slot = self.new_slot(to_ty);
            let addr = self.address(slot);
            self.run(if to_ty == I128 { f::f64_to_i128 } else { f::f64_to_u128 }, vec![x, addr], Ty::Unit);
            let (lo, hi) = self.load128(slot);
            return self.deliver128(lo, hi, to_ty, to);
        }
        let (lo, hi) = if from.is_signed() {
            let s = if from == Ty::I64 { a } else { self.emit(Inst::Cast { from, to: Ty::I64, a }) };
            let lo = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: s });
            let s63 = self.constant(Ty::U64, 63);
            let hi = self.plain(BinOp::Shr, Ty::I64, s, s63);
            let hi = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: hi });
            (lo, hi)
        } else {
            let lo = if from == Ty::U64 { a } else { self.emit(Inst::Cast { from, to: Ty::U64, a }) };
            let hi = self.constant(Ty::U64, 0);
            (lo, hi)
        };
        self.deliver128(lo, hi, to_ty, to)
    }

    /// Lower compound assignment (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`) on 128-bit integers.
    pub(super) fn assign_op128(&mut self, n: Node) {
        let t = self.ty(n.a);
        let signed = t == I128;
        let trap = !self.sigs.is_library();
        let pos = self.pos(n.start);
        if n.op == 8 || n.op == 9 {
            let (place, s, ok) = if n.c != 0 {
                let p = self.place(n.a, false);
                let p = self.stable(p, CF | self.flags(n.b));
                let (s, ok) = self.shift_rhs_128(n.b, 128);
                (p, self.keep_as(s, Ty::U64), self.keep_as(ok, Ty::Bool))
            } else {
                let (s, ok) = self.shift_rhs_128(n.b, 128);
                let (sv, okv) = (self.keep_as(s, Ty::U64), self.keep_as(ok, Ty::Bool));
                let p = self.place(n.a, false);
                (self.stable(p, CF), sv, okv)
            };
            if trap {
                let msg = if n.op == 8 { "attempt to shift left with overflow" } else { "attempt to shift right with overflow" };
                self.guard_checked(|l| l.take(ok), msg, pos);
            }
            let a = self.load128(place);
            let s = self.take(s);
            let (lo, hi) = self.shift128(n.op == 8, signed, a, s);
            self.store128(place, lo, hi);
            return;
        }
        let (place, bp) = if n.c != 0 {
            let p = self.place(n.a, false);
            let p = self.stable(p, CF | self.flags(n.b));
            (p, self.eval128(n.b))
        } else {
            let bp = self.eval128(n.b);
            let p = self.place(n.a, false);
            (self.stable(p, CF), bp)
        };
        let (a, b) = (self.load128(place), self.load128(bp));
        let (lo, hi) = self.arith128(n.op, signed, a, b, trap, pos);
        self.store128(place, lo, hi);
    }

    /// Choose `(a_lo, a_hi)` or `(b_lo, b_hi)` based on `cond`.
    fn either128(&mut self, cond: Value, a: (Value, Value), b: (Value, Value)) -> (Value, Value) {
        let (r_lo, r_hi) = (self.new_local(Ty::U64), self.new_local(Ty::U64));
        self.emit(Inst::Set(r_lo, a.0));
        self.emit(Inst::Set(r_hi, a.1));
        let (bl, bh) = (self.keep_as(b.0, Ty::U64), self.keep_as(b.1, Ty::U64));
        let (not, join) = (self.label(), self.label());
        self.end(Term::Branch { cond, then: join, els: not });
        self.place_label(not);
        let (bl, bh) = (self.take(bl), self.take(bh));
        self.emit(Inst::Set(r_lo, bl));
        self.emit(Inst::Set(r_hi, bh));
        self.jump(join);
        self.place_label(join);
        (self.emit(Inst::Get(r_lo)), self.emit(Inst::Get(r_hi)))
    }

    /// Lower built-in integer methods on `i128` / `u128`.
    pub(super) fn int_method128(&mut self, id: u32, n: Node, to: To) -> Value {
        let (t, result) = (self.ty(n.a), self.c.ty(id));
        let signed = t == I128;
        let arg = if n.c > 0 { self.p.extra[n.b as usize] } else { NONE };
        let pos = self.pos(self.p.extra[n.b as usize - NAME + 2]);
        let ap = self.eval128(n.a);
        let ops = [BinOp::Add, BinOp::Sub, BinOp::Mul];
        let to_out = if to == To::Value { To::Nowhere } else { to };
        match n.op {
            ..method::WRAPPING => {
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let (lo, hi) = match n.op { 0 => self.add128_wrap(a, b), 1 => self.sub128_wrap(a, b), _ => self.mul128_wrap(a, b) };
                self.deliver128(lo, hi, t, to)
            }
            method::CHECKED_ADD..=method::CHECKED_MUL | method::CHECKED_NEG => {
                let ((lo, hi), ok) = if n.op == method::CHECKED_NEG {
                    let a = self.load128(ap);
                    let z = self.constant(Ty::U64, 0);
                    self.exact128(BinOp::Sub, signed, (z, z), a)
                } else {
                    let bp = self.eval128(arg);
                    let (a, b) = (self.load128(ap), self.load128(bp));
                    self.exact128(ops[(n.op - method::CHECKED_ADD) as usize], signed, a, b)
                };
                let (lo, hi) = (self.keep_as(lo, Ty::U64), self.keep_as(hi, Ty::U64));
                self.perhaps(result, ok, to_out, |l, home| {
                    let (lo, hi) = (l.take(lo), l.take(hi));
                    l.store128(home, lo, hi);
                })
            }
            method::OVERFLOWING_ADD..=method::OVERFLOWING_MUL => {
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let ((lo, hi), ok) = self.exact128(ops[(n.op - method::OVERFLOWING_ADD) as usize], signed, a, b);
                let over = self.emit(Inst::Not { ty: Ty::Bool, a: ok });
                let out = self.target(to_out, result);
                let ((x, _), (y, _)) = (self.field(out, result, 0), self.field(out, result, 1));
                self.store128(x, lo, hi);
                self.store(y, Ty::Bool, over);
                self.landed(out, result, to_out);
                NO_VALUE
            }
            method::SATURATING_ADD..=method::SATURATING_MUL => {
                let op = ops[(n.op - method::SATURATING_ADD) as usize];
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let ((lo, hi), ok) = self.exact128(op, signed, a, b);
                let (end_lo, end_hi) = if !signed {
                    let v = if op == BinOp::Sub { 0 } else { u64::MAX };
                    (self.constant(Ty::U64, v), self.constant(Ty::U64, v))
                } else {
                    let (a, b) = (self.load128(ap), self.load128(bp));
                    let x = if op == BinOp::Mul { self.plain(BinOp::Xor, Ty::U64, a.1, b.1) } else { b.1 };
                    let xs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: x });
                    let s63 = self.constant(Ty::U64, 63);
                    let sign = self.plain(BinOp::Shr, Ty::I64, xs, s63);
                    let sign = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: sign });
                    let (mlo, mhi) = if op == BinOp::Sub {
                        (self.constant(Ty::U64, 0), self.constant(Ty::U64, 1u64 << 63))
                    } else {
                        (self.constant(Ty::U64, u64::MAX), self.constant(Ty::U64, (1u64 << 63) - 1))
                    };
                    (self.plain(BinOp::Xor, Ty::U64, mlo, sign), self.plain(BinOp::Xor, Ty::U64, mhi, sign))
                };
                let (rlo, rhi) = self.either128(ok, (lo, hi), (end_lo, end_hi));
                self.deliver128(rlo, rhi, t, to)
            }
            method::CHECKED_DIV | method::CHECKED_REM => {
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let b_or = self.plain(BinOp::Or, Ty::U64, b.0, b.1);
                let zero = self.constant(Ty::U64, 0);
                let mut cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::U64, a: b_or, b: zero });
                if signed {
                    let min_hi = self.constant(Ty::U64, 1u64 << 63);
                    let all1 = self.constant(Ty::U64, u64::MAX);
                    let e1 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: a.0, b: zero });
                    let e2 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: a.1, b: min_hi });
                    let e3 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: b.0, b: all1 });
                    let e4 = self.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: b.1, b: all1 });
                    let m1 = self.plain(BinOp::And, Ty::Bool, e1, e2);
                    let m2 = self.plain(BinOp::And, Ty::Bool, e3, e4);
                    let ov = self.plain(BinOp::And, Ty::Bool, m1, m2);
                    let ok = self.emit(Inst::Not { ty: Ty::Bool, a: ov });
                    cond = self.plain(BinOp::And, Ty::Bool, cond, ok);
                }
                self.if_so(result, cond, to_out, |l| {
                    let (a, b) = (l.load128(ap), l.load128(bp));
                    l.slots.push(Slot { size: 32, align: 8 });
                    let out = Place::Slot(SlotId(l.slots.len() as u32 - 1), 0);
                    let addr = l.address(out);
                    l.run(if signed { f::i128_divrem } else { f::u128_divrem }, vec![a.0, a.1, b.0, b.1, addr], Ty::Unit);
                    let off = if n.op == method::CHECKED_DIV { 0 } else { 16 };
                    let p = l.new_locals(t);
                    let (lo, hi) = (l.load(Self::part(out, off, 0), Ty::U64), l.load(Self::part(out, off + 8, 0), Ty::U64));
                    l.store128(p, lo, hi);
                    (p, t)
                })
            }
            method::POW | method::WRAPPING_POW | method::CHECKED_POW | method::SATURATING_POW => {
                let exp = self.expr(arg, To::Value);
                let exp = self.keep_as(exp, Ty::U32);
                if n.op == method::POW {
                    self.guard_checked(|l| {
                        let (al, ah) = l.load128(ap);
                        let e = l.take(exp);
                        let s = l.constant(Ty::Bool, signed as u64);
                        l.run(f::u128_pow_fits, vec![al, ah, e, s], Ty::Bool)
                    }, "attempt to exponentiate with overflow", Pos::LIBRARY);
                }
                let out = self.new_slot(t);
                let (al, ah) = self.load128(ap);
                let e = self.take(exp);
                let addr = self.address(out);
                self.run(f::u128_pow, vec![al, ah, e, addr], Ty::Unit);
                let (rlo, rhi) = self.load128(out);
                if n.op == method::POW || n.op == method::WRAPPING_POW {
                    return self.deliver128(rlo, rhi, t, to);
                }
                let (rlo, rhi) = (self.keep_as(rlo, Ty::U64), self.keep_as(rhi, Ty::U64));
                let (al, ah) = self.load128(ap);
                let e = self.take(exp);
                let s = self.constant(Ty::Bool, signed as u64);
                let ok = self.run(f::u128_pow_fits, vec![al, ah, e, s], Ty::Bool);
                if n.op == method::CHECKED_POW {
                    return self.perhaps(result, ok, to_out, |l, home| {
                        let (lo, hi) = (l.take(rlo), l.take(rhi));
                        l.store128(home, lo, hi);
                    });
                }
                let (end_lo, end_hi) = if !signed {
                    (self.constant(Ty::U64, u64::MAX), self.constant(Ty::U64, u64::MAX))
                } else {
                    let e = self.take(exp);
                    let e = self.emit(Inst::Cast { from: Ty::U32, to: Ty::U64, a: e });
                    let one = self.constant(Ty::U64, 1);
                    let odd = self.plain(BinOp::And, Ty::U64, e, one);
                    let zero = self.constant(Ty::U64, 0);
                    let odd = self.plain(BinOp::Sub, Ty::U64, zero, odd);
                    let (_, ah) = self.load128(ap);
                    let hs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: ah });
                    let s63 = self.constant(Ty::U64, 63);
                    let sign = self.plain(BinOp::Shr, Ty::I64, hs, s63);
                    let sign = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: sign });
                    let flip = self.plain(BinOp::And, Ty::U64, sign, odd);
                    let mlo = self.constant(Ty::U64, u64::MAX);
                    let mhi = self.constant(Ty::U64, (1u64 << 63) - 1);
                    (self.plain(BinOp::Xor, Ty::U64, mlo, flip), self.plain(BinOp::Xor, Ty::U64, mhi, flip))
                };
                let (lo, hi) = (self.take(rlo), self.take(rhi));
                let (lo, hi) = self.either128(ok, (lo, hi), (end_lo, end_hi));
                self.deliver128(lo, hi, t, to)
            }
            method::INT_ABS => {
                let (al, ah) = self.load128(ap);
                let hs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: ah });
                let zero = self.constant(Ty::I64, 0);
                let neg = self.emit(Inst::Cmp { op: CmpOp::Lt, ty: Ty::I64, a: hs, b: zero });
                let (r_lo, r_hi) = (self.new_local(Ty::U64), self.new_local(Ty::U64));
                self.emit(Inst::Set(r_lo, al));
                self.emit(Inst::Set(r_hi, ah));
                let (less, join) = (self.label(), self.label());
                self.end(Term::Branch { cond: neg, then: less, els: join });
                self.place_label(less);
                self.guard_checked(|l| {
                    let (lo, hi) = (l.emit(Inst::Get(r_lo)), l.emit(Inst::Get(r_hi)));
                    let z = l.constant(Ty::U64, 0);
                    let min_hi = l.constant(Ty::U64, 1u64 << 63);
                    let e1 = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: lo, b: z });
                    let e2 = l.emit(Inst::Cmp { op: CmpOp::Eq, ty: Ty::U64, a: hi, b: min_hi });
                    let is_min = l.plain(BinOp::And, Ty::Bool, e1, e2);
                    l.emit(Inst::Not { ty: Ty::Bool, a: is_min })
                }, "attempt to negate with overflow", Pos::LIBRARY);
                let (lo, hi) = (self.emit(Inst::Get(r_lo)), self.emit(Inst::Get(r_hi)));
                let z = self.constant(Ty::U64, 0);
                let (nlo, nhi) = self.sub128_wrap((z, z), (lo, hi));
                self.emit(Inst::Set(r_lo, nlo));
                self.emit(Inst::Set(r_hi, nhi));
                self.jump(join);
                self.place_label(join);
                let (lo, hi) = (self.emit(Inst::Get(r_lo)), self.emit(Inst::Get(r_hi)));
                self.deliver128(lo, hi, t, to)
            }
            method::REM_EUCLID => {
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let (rlo, rhi) = self.divrem128(false, signed, a, b, pos);
                if !signed { return self.deliver128(rlo, rhi, t, to) }
                let rhs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: rhi });
                let zero = self.constant(Ty::I64, 0);
                let ok = self.emit(Inst::Cmp { op: CmpOp::Ge, ty: Ty::I64, a: rhs, b: zero });
                let (bl, bh) = self.load128(bp);
                let bhs = self.emit(Inst::Cast { from: Ty::U64, to: Ty::I64, a: bh });
                let s63 = self.constant(Ty::U64, 63);
                let s = self.plain(BinOp::Shr, Ty::I64, bhs, s63);
                let s = self.emit(Inst::Cast { from: Ty::I64, to: Ty::U64, a: s });
                let blx = self.plain(BinOp::Xor, Ty::U64, bl, s);
                let bhx = self.plain(BinOp::Xor, Ty::U64, bh, s);
                let (size_lo, size_hi) = self.sub128_wrap((blx, bhx), (s, s));
                let (olo, ohi) = self.add128_wrap((rlo, rhi), (size_lo, size_hi));
                let (lo, hi) = self.either128(ok, (rlo, rhi), (olo, ohi));
                self.deliver128(lo, hi, t, to)
            }
            _ => {
                // MIN / MAX
                let bp = self.eval128(arg);
                let (a, b) = (self.load128(ap), self.load128(bp));
                let cond = self.cmp128(if n.op == method::MIN { CmpOp::Le } else { CmpOp::Ge }, signed, a, b);
                let (lo, hi) = self.either128(cond, a, b);
                self.deliver128(lo, hi, t, to)
            }
        }
    }

    /// Lower `for x in a..b` / `for x in a..=b` when the endpoints are `i128` or `u128`.
    pub(super) fn for_range128(&mut self, n: Node, decl: Option<u32>) {
        let to = self.p.extra[n.a as usize + 3];
        let t = self.ty(n.b);
        let signed = t == I128;
        let first = self.eval128(n.b);
        let end = self.eval128(to);
        let mut var = Place::Zero;
        let mut own = false;
        if let Some(d) = decl {
            let info = self.c.decls[d as usize];
            var = self.new_place(self.c.vars.settle(info.ty), info.mem);
            self.homes[d as usize] = var;
            own = !info.mutable && !info.mem;
        }
        let count = if own && matches!(var, Place::Locals(_)) { var } else { self.new_locals(t) };
        let (fl, fh) = self.load128(first);
        self.store128(count, fl, fh);
        let (head, body, next, exit) = (self.label(), self.label(), self.label(), self.label());
        let closed = n.op == range::CLOSED;
        let test = |l: &mut Self, op, then, els| {
            let a = l.load128(count);
            let b = l.load128(end);
            let cond = l.cmp128(op, signed, a, b);
            l.end(Term::Branch { cond, then, els });
        };
        if closed { test(self, CmpOp::Le, body, exit) } else { self.jump(head) }
        self.depth += 1;
        if !closed {
            self.place_label(head);
            test(self, CmpOp::Lt, body, exit);
        }
        self.place_label(body);
        if !own && var != Place::Zero {
            let (lo, hi) = self.load128(count);
            self.store128(var, lo, hi);
        }
        self.turn(n.c, next, exit);
        if closed {
            let step = self.label();
            test(self, CmpOp::Eq, exit, step);
            self.place_label(step);
        }
        let a = self.load128(count);
        let one = (self.constant(Ty::U64, 1), self.constant(Ty::U64, 0));
        let (lo, hi) = self.add128_wrap(a, one);
        self.store128(count, lo, hi);
        self.jump(if closed { body } else { head });
        self.depth -= 1;
        self.place_label(exit);
    }

    /// Lower `(a..b).rev() / .step_by(s) / .enumerate()` when the endpoints are `i128` or `u128`.
    pub(super) fn for_steps128(&mut self, n: Node, h: Head, decl: Option<u32>, first: Option<(u32, Place)>) {
        let r = self.p.nodes[h.of as usize];
        let t = self.ty(r.a);
        let signed = t == I128;
        let ap = self.eval128(r.a);
        let bp = self.eval128(r.b);
        let step = if h.step == NONE { None } else {
            let s = self.number(h.step, 0);
            let cond = self.compare_words(CmpOp::Ne, s, Held::Num(0));
            let [_, _, at, ..] = std::array::from_fn::<u32, 5, _>(|i| self.p.extra[self.step_name(n, h) + i]);
            let pos = self.pos(at);
            self.check_text(cond, "assertion failed: step != 0", pos);
            Some(s)
        };
        let var = decl.map(|d| self.variable(d));
        let (cur, last) = (self.new_locals(t), self.new_locals(t));
        let (body, next, exit, start) = (self.label(), self.label(), self.label(), self.label());
        let closed = r.op == range::CLOSED;
        let (x, y) = (self.load128(ap), self.load128(bp));
        let cond = self.cmp128(if closed { CmpOp::Le } else { CmpOp::Lt }, signed, x, y);
        self.end(Term::Branch { cond, then: start, els: exit });
        self.place_label(start);
        let (low, mut high) = (self.load128(ap), self.load128(bp));
        if !closed {
            let one = (self.constant(Ty::U64, 1), self.constant(Ty::U64, 0));
            high = self.sub128_wrap(high, one);
        }
        let (from, to) = if h.reverse { (high, low) } else { (low, high) };
        self.store128(cur, from.0, from.1);
        self.store128(last, to.0, to.1);
        let count = first.map(|_| self.new_local(Ty::Usize));
        if let Some(c) = count { let zero = self.constant(Ty::Usize, 0); self.emit(Inst::Set(c, zero)); }
        self.jump(body);
        self.depth += 1;
        self.place_label(body);
        if let Some(p) = var { let (lo, hi) = self.load128(cur); self.store128(p, lo, hi) }
        if let Some(c) = count { let v = self.emit(Inst::Get(c)); self.set_number(first, v) }
        self.turn(n.c, next, exit);
        let (a, b) = (self.load128(cur), self.load128(last));
        let more = self.label();
        let cond = match step {
            None => self.cmp128(CmpOp::Eq, signed, a, b),
            Some(s) => {
                let left = if h.reverse { self.sub128_wrap(a, b) } else { self.sub128_wrap(b, a) };
                let sv = self.take(s);
                let sv = self.emit(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: sv });
                let s = (sv, self.constant(Ty::U64, 0));
                self.cmp128(CmpOp::Lt, false, left, s)
            }
        };
        self.end(Term::Branch { cond, then: exit, els: more });
        self.place_label(more);
        let by = match step {
            None => (self.constant(Ty::U64, 1), self.constant(Ty::U64, 0)),
            Some(s) => {
                let sv = self.take(s);
                let sv = self.emit(Inst::Cast { from: Ty::Usize, to: Ty::U64, a: sv });
                (sv, self.constant(Ty::U64, 0))
            }
        };
        let a = self.load128(cur);
        let (lo, hi) = if h.reverse { self.sub128_wrap(a, by) } else { self.add128_wrap(a, by) };
        self.store128(cur, lo, hi);
        if let Some(c) = count { self.step(c) }
        self.jump(body);
        self.depth -= 1;
        self.place_label(exit);
    }
}
