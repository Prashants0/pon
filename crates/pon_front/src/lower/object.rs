//! `dyn Trait`: tables of functions, and calls through them. See `object`.
//!
//! The functions in a table know the type of the value, so they get only its address, where a function of
//! the trait for the `dyn` itself gets that of the table too: `through_table` leads from there to here.
use super::*;

/// What a table of the program is made of.
#[derive(PartialEq)]
pub(super) enum Holds {
    Constant(Arc<Tree>),
    /// The functions that something of this type has for the `dyn`.
    Functions(Tv),
}

/// `f::<dyn Trait>`, where `f` is the function `k` in the table.
pub fn through_table(sym: SymId, k: u32, mut tt: Types) -> Option<Lowered> {
    alone(&mut tt, |mut l| {
        let count = l.sigs.function(sym)?.params.len();
        let (mut types, ret, _) = l.header(sym)?;
        let whole = by_address(&l.tt, &l.c.vars, &types[..count], ret)?;
        let params = l.begin(&types[..count], ret, whole);
        let (data, table) = (l.word(params[0].0, 0), l.word(params[0].0, 1));
        types[0] = match l.tt.owner(types[0]) { Some((s, _)) => l.tt.with(s, vec![U8]).ok()?, None => l.tt.def(Kind::Ref, U8, 0) };
        let whole = by_address(&l.tt, &l.c.vars, &types[..count], ret)?;
        let mut list = l.result_address();
        list.push(data);
        l.pass_on(&mut list, &params[1..], whole >> 1);
        list.push(l.emit(Inst::Load { ty: Ty::Usize, addr: table, off: 8 * (k as i32 + 1) }));
        let v = l.emit(Inst::CallAt { args: list.into(), ret: l.ret });
        l.give_back(v);
        let count = l.params;
        l.finished(sym, count, vec![])
    })
}
/// What a table of `dyn Fn(..)` has for something of type `t`: a function with the address of that and the arguments.
/// `once`: afterwards it is gone.
pub fn entry(sym: SymId, t: Tv, once: bool, mut tt: Types) -> Option<Lowered> {
    alone(&mut tt, |mut l| {
        let mut of = t;
        while let Some(to) = l.tt.boxed(of).or_else(|| l.tt.get(of).filter(|_| l.tt.is_ref(of)).map(|d| d.elem)) { of = to }
        let (params, ret) = l.tt.called_as(of)?;
        let mut types = vec![UNIT];
        types.extend(l.tt.parts(params, Kind::Tuple));
        let whole = fits_in(&l.tt, &l.c.vars, &types, ret, ROOM - 2)?;
        types[0] = USIZE;
        let params = l.begin(&types, ret, whole);
        let Place::Locals(at) = params[0].0 else { return None };
        let v = l.call_held(Place::Ptr(Local(at), 0), t, once, &params[1..], ret)?;
        l.give_back(v);
        let count = l.params;
        l.finished(sym, count, vec![])
    })
}
/// Make a function that has no text.
pub(super) fn alone(tt: &mut Types, make: impl FnOnce(Lower) -> Option<Lowered>) -> Option<Lowered> {
    let mut p = Parser::new("", None);
    let mut checked = Checked { turned: NONE, ..Checked::default() };
    let mut ground = Ground::default();
    let mut l = Lower::new(&mut p, &mut checked, tt, (0, 0), &mut ground);
    l.flags.none = true;
    make(l)
}

impl Lower<'_, '_, '_> {
    /// The parameters of a function without text: where their values are. A reference is there itself.
    fn begin(&mut self, types: &[Tv], ret: Tv, whole: u8) -> Vec<(Place, Tv)> {
        self.returned = ret;
        let several = self.layout(ret).scalars > 1;
        if several { self.ret_to = Place::Ptr(self.new_local(Ty::Usize), 0) }
        self.ret = if several { Ty::Unit } else { self.one_scalar(ret) };
        let all = types.iter().enumerate().map(|(i, &t)| { let indirect = whole >> i & 1 != 0; let p = self.param(t, indirect); (if indirect { p } else { self.own_place(p, t) }, t) }).collect();
        self.params = self.locals.len() as u32;
        all
    }
    fn result_address(&mut self) -> Vec<Value> { if let Place::Ptr(at, _) = self.ret_to { vec![self.emit(Inst::Get(at))] } else { vec![] } }
    fn give_back(&mut self, v: Value) { self.end(Term::Return((self.ret != Ty::Unit).then_some(v))) }
    /// Give values that this function has got to another one. `whole` has a bit for each that goes by address.
    fn pass_on(&mut self, list: &mut Vec<Value>, params: &[(Place, Tv)], whole: u8) {
        for (i, &(p, t)) in params.iter().enumerate() {
            if self.layout(t).scalars == 0 { continue }
            if whole >> i & 1 != 0 { let p = self.in_memory(p, t); list.push(self.address(p)); continue }
            if is_single(t) { list.push(self.load(p, machine(t))); continue }
            for (i, (ty, off)) in self.scalars(t).into_iter().enumerate() { list.push(self.load(Self::part(p, off, i as u32), ty)) }
        }
    }
    /// Call what is at `p`, which outlasts this block, with these arguments. `once`: afterwards nothing is there.
    fn call_held(&mut self, p: Place, t: Tv, once: bool, params: &[(Place, Tv)], ret: Tv) -> Option<Value> {
        let mut types = vec![UNIT];
        types.extend(params.iter().map(|p| p.1));
        // In a table, or a pointer to a function.
        let away = |l: &mut Self, data: Option<Value>, at: Value| {
            let whole = fits_in(&l.tt, &l.c.vars, &types, ret, ROOM - 1 - data.is_some() as u64)?;
            let mut list = l.result_address();
            list.extend(data);
            l.pass_on(&mut list, params, whole >> 1);
            list.push(at);
            Some(l.emit(Inst::CallAt { args: list.into(), ret: l.ret }))
        };
        // An object, by address and table.
        let object = |l: &mut Self| {
            let (data, table) = (l.word(p, 0), l.word(p, 1));
            let at = l.emit(Inst::Load { ty: Ty::Usize, addr: table, off: 8 });
            away(l, Some(data), at)
        };
        if let Some(to) = self.tt.get(t).filter(|_| self.tt.is_ref(t)).map(|d| self.c.vars.settle(d.elem)) {
            if self.tt.is_object(to) { return object(self) }
            let p = self.led(p, t);
            let p = self.stable(p, CF);
            return self.call_held(p, to, false, params, ret);
        }
        if let Some(to) = self.tt.boxed(t) {
            let calls = self.tt.object_calls(to);
            let v = if calls.is_some() { object(self)? } else {
                let p = Place::Val(self.word(p, 0), 0);
                let p = self.stable(p, CF);
                self.call_held(p, to, once, params, ret)?
            };
            if !once { return Some(v) }
            // What was in it is gone already, unless it could have been called again.
            return Some(self.after(v, |l| if calls.is_none_or(|c| c == crate::instance::Calls::Once) { let at = l.word(p, 0); l.emit(Inst::CallC { f: CFn::Free, args: vec![at] }); } else { l.drop_value(p, t) }));
        }
        if self.tt.is_pointer(t) { let at = self.word(p, 0); return away(self, None, at) }
        let callee = self.tt.as_struct(t).filter(|s| s.closure.is_some())?.sym;
        let (env, owned) = self.tt.handed(&self.c.vars, t);
        types[0] = env;
        let whole = by_address(&self.tt, &self.c.vars, &types, ret)?;
        let mut list = self.result_address();
        if self.tt.is_ref(env) { list.push(self.address(p)) } else { self.pass_on(&mut list, &[(p, env)], whole) }
        self.pass_on(&mut list, params, whole >> 1);
        let v = self.run(callee, list, self.ret);
        Some(if once && !owned { self.after(v, |l| l.drop_value(p, t)) } else { v })
    }
    /// The result `v` of a call after something else is done.
    fn after(&mut self, v: Value, then: impl FnOnce(&mut Self)) -> Value {
        let kept = if self.ret == Ty::Unit { Held::Now(NO_VALUE) } else { self.keep_as(v, self.ret) };
        then(self);
        self.take(kept)
    }

    /// The table of what a value of type `t` has for the `dyn` `o`.
    pub(super) fn functions(&mut self, t: Tv, o: Tv) -> Value {
        // Of a cell, the table is about what is in it.
        let of = |t: Tv| self.c.vars.settle(self.tt.in_cell(t).filter(|_| self.tt.object_in(o).is_some_and(|i| i != o)).unwrap_or(t));
        let (t, o) = (of(t), of(o));
        let what = Holds::Functions(t);
        let i = self.tables.iter().position(|s| s.0 == o && s.1 == what).unwrap_or_else(|| {
            let mut all = vec![self.tt.owns(&self.c.vars, t).then(|| self.helper_of(t, Helper::Drop))];
            if let Some(calls) = self.tt.object_calls(o) { all.push(Some(self.helper_of(t, if calls == crate::instance::Calls::Once { Helper::CallOnce } else { Helper::Call }))) }
            // The one that drops it is the first in each table.
            let mut wanted: Vec<_> = self.tt.in_table(o).into_iter().map(Some).collect();
            for (_, own) in self.tt.tables_within(o) { wanted.push(None); wanted.extend(own.into_iter().map(Some)) }
            for w in wanted {
                let Some((is, f)) = w else { all.push(all[0]); continue };
                let env: Vec<Tv> = std::iter::once(t).chain(is.args[1..].iter().copied()).collect();
                let f = self.tt.chosen(f, &env);
                self.tt.blocked |= f.is_none();
                all.push(f);
            }
            let funcs: Vec<(u32, SymId)> = all.iter().enumerate().filter_map(|(i, f)| Some((8 * i as u32, (*f)?))).collect();
            for (_, f) in &funcs { self.c.callees.add(*f); }
            let table = Table { bytes: vec![0; 8 * all.len()], funcs, ..Table::default() };
            self.tables.push((o, what, table.into()));
            self.tables.len() - 1
        });
        self.emit(Inst::TableAddr(i as u32))
    }
    /// The reference `n.a`, which `n` turns into one to the `dyn` `o`.
    pub(super) fn object_view(&mut self, n: Node, o: Tv) -> View {
        let from = self.ty(n.a);
        let x = self.tt.get(from).map_or(from, |d| self.c.vars.settle(d.elem));
        if let Some(x) = self.tt.object_in(x) {
            let v = self.view(n.a);
            let [at, table] = self.both(v);
            let o = self.tt.object_in(o).unwrap_or(o);
            return View { at: Place::Val(at, 0), len: Length::Val(self.table_of_super(table, x, o)) };
        }
        self.keep_borrowed(self.p.nodes[n.a as usize]);
        let p = self.place(n.a, true);
        let t = self.ty(n.a);
        View { at: self.in_memory(p, t), len: Length::Val(self.functions(t, o)) }
    }
    /// The `Box`, `Rc` or `Weak` `n.a` in that way, or one of an array that becomes one of a slice, which goes to `p`.
    pub(super) fn object_box(&mut self, n: Node, p: Place, t: Tv) {
        let from = self.c.ty(n.a);
        self.expr_into(n.a, p, from);
        let (Some((_, x)), Some((_, o))) = (self.tt.owner(from), self.tt.owner(t)) else { return };
        let word = if self.tt.object_in(o).is_some() && let Some(x) = self.tt.object_in(x) { let table = self.word(p, 1); let o = self.tt.object_in(o).unwrap_or(o); self.table_of_super(table, x, o) } else if self.tt.object_in(o).is_some() { self.functions(x, o) } else { let len = self.tt.get(x).map_or(0, |d| d.len); self.constant(Ty::Usize, len) };
        self.set_word(p, 1, word);
    }
    /// The table for the `dyn` `o` in that of something for the `dyn` `x`.
    fn table_of_super(&mut self, table: Value, x: Tv, o: Tv) -> Value {
        let Some(at) = self.tt.table_within(x, self.c.vars.settle(o)) else { self.tt.blocked = true; return table };
        let by = self.constant(Ty::Usize, 8 * at as u64);
        self.plain(BinOp::Add, Ty::Usize, table, by)
    }
    /// Something at a place that has both words of what leads to a `dyn`.
    pub(super) fn object_place(&mut self, id: u32, later: u8) -> Place {
        let v = self.view(id);
        let v = self.steady(v, later);
        let [at, table] = self.both(v);
        let p = Place::Locals(self.new_local(Ty::Usize).0);
        self.new_local(Ty::Usize);
        self.set_word(p, 0, at);
        self.set_word(p, 1, table);
        p
    }
    /// Free what a `Box` at `p`, which outlasts this block, holds, but not its memory.
    pub(super) fn drop_boxed(&mut self, p: Place, to: Tv) {
        if let Some(elem) = self.tt.get(to).filter(|d| d.kind == Kind::Slice).map(|d| self.c.vars.settle(d.elem)) {
            if !self.tt.owns(&self.c.vars, elem) { return }
            let v = self.words_at(p);
            let v = self.steady(v, CF);
            let len = self.held(v.len);
            return self.drop_elements(v.at, Held::Num(0), len, elem);
        }
        if to == STR { return }
        if self.tt.object_in(to).is_none() {
            let p = Place::Val(self.word(p, 0), 0);
            let p = self.stable(p, CF);
            return self.drop_value(p, to);
        }
        let table = self.word(p, 1);
        let f = self.emit(Inst::Load { ty: Ty::Usize, addr: table, off: 0 });
        let Held::Local(f) = self.keep_as(f, Ty::Usize) else { return };
        let (some, none) = (self.label(), self.label());
        let (a, b) = (self.emit(Inst::Get(f)), self.constant(Ty::Usize, 0));
        let cond = self.emit(Inst::Cmp { op: CmpOp::Ne, ty: Ty::Usize, a, b });
        self.end(Term::Branch { cond, then: some, els: none });
        self.place_label(some);
        let mut at = self.word(p, 0);
        if !self.tt.is_object(to) { let by = self.constant(Ty::Usize, 8); at = self.plain(BinOp::Add, Ty::Usize, at, by) }
        let args = vec![at, self.emit(Inst::Get(f))];
        self.emit(Inst::CallAt { args: args.into(), ret: Ty::Unit });
        self.jump(none);
        self.place_label(none);
    }
}
