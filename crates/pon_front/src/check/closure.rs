//! Closures: what they take and give, and calls of values.
use super::*;
use crate::instance::{self, Calls};
use crate::traits::Trait;
use crate::Type;
use crate::types::Names;

/// A closure in the function being checked.
#[derive(Clone, Debug)]
pub struct Inner {
    pub node: u32,
    /// Its number in the plan, which counts those that a copy does not look at.
    pub planned: u32,
    pub ty: Tv,
    /// The declarations of its parameters, and those in its body from there on.
    pub decls: (u32, u32),
    pub count: u32,
    pub moves: bool,
    pub body: u32,
    /// It is the name of a function as a value, so its body only calls that.
    pub named: bool,
    /// The function that this is, if its code does nothing but call that with what it gets.
    pub direct: Option<SymId>,
    /// Where `extra` has what is written of its parameters.
    pub params: u32,
    pub keeps: Vec<Keep>,
    /// What is in the first of two regions gets into the second, because of what is at this place of
    /// the body. The regions are `'static`, those of the closure, the lifetimes of the function and those of its
    /// type parameters, in this order.
    pub flows: Vec<(u32, u32, (u32, u32))>,
}
/// A place that a closure keeps: a variable and the steps from there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Keep {
    pub root: u32, pub steps: Vec<u32>, pub how: Hold,
    /// Why it does.
    pub at: (u32, u32),
    /// The expression that takes it, and the variable that has it in the body.
    pub node: u32, pub decl: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Hold { Ref, Mut, Value }

impl Checked {
    /// Where a closure stands.
    pub fn closure_at(&self, p: &Parser, k: usize) -> (u32, u32) { let n = p.nodes[self.inner[k].node as usize]; (n.start, n.end) }
}

impl Checker<'_, '_, '_> {
    /// What is wanted of a closure that is given to something of this type, which bounds tell: the
    /// types that it takes, and what it gives.
    fn wanted_call(&mut self, t: Tv) -> Option<(Vec<Tv>, Option<Tv>, Option<(Calls, Origin)>)> {
        let t = self.res(t);
        if let Some((params, ret)) = self.tt.called_as(t).filter(|_| self.tt.is_pointer(t)) { return Some((self.tt.parts(self.res(params), Kind::Tuple).to_vec(), Some(ret), None)) }
        if self.tt.object_calls(t).is_some() && let Some((params, ret)) = self.tt.called_as(t) { return Some((self.tt.parts(self.res(params), Kind::Tuple).to_vec(), Some(ret), None)) }
        if !is_var(t) { return None }
        let same = |c: &Self, a: Tv| c.res(a) == t;
        let all = self.tt.wants.iter().filter(|w| instance::calls(w.is.of).is_some() && same(self, w.is.args[0]));
        let Some(w) = all.clone().next().cloned() else {
            // A trait of the program may ask for it.
            let given: Vec<Trait> = self.tt.wants.iter().filter(|w| !instance::is_std(w.is.of) && same(self, w.is.args[0])).map(|w| w.is.clone()).collect();
            return given.into_iter().find_map(|is| self.asked_call(is, 0));
        };
        // Of several bounds rustc knows only those next to the closure, so what asks for less decides.
        let least = all.filter_map(|w| instance::calls(w.is.of)).max()?;
        let params = self.res(w.is.args[1]);
        if is_var(params) { return None }
        let ret = w.assoc.first().map(|a| a.1);
        Some((self.tt.parts(params, Kind::Tuple).to_vec(), ret, w.by.map(|b| (least, b))))
    }

    fn asked_call(&mut self, by: Trait, depth: u32) -> Option<(Vec<Tv>, Option<Tv>, Option<(Calls, Origin)>)> {
        if depth > 8 { return None }
        for (i, (is, assoc)) in self.tt.asked_for_by(&by).into_iter().enumerate() {
            let Some(calls) = instance::calls(is.of) else { if let Some(found) = self.asked_call(is, depth + 1) { return Some(found) } continue };
            let params = self.res(is.args[1]);
            if is_var(params) { return None }
            return Some((self.tt.parts(params, Kind::Tuple).to_vec(), assoc.first().map(|a| a.1), Some((calls, std::rc::Rc::new((by.of, i, by.args))))));
        }
        None
    }

    pub(super) fn closure(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let words = |c: &Self, i: usize| c.p.extra[n.a as usize + i];
        let count = words(self, 0) as usize;
        let wanted = match exp { Exp::Has(t) | Exp::Like(t) => self.wanted_call(t), _ => None };
        let points = match exp { Exp::Has(t) | Exp::Like(t) => Some(self.res(t)).filter(|t| self.tt.is_pointer(*t) || self.tt.object_calls(*t).is_some()), _ => None };
        let ret = self.written(words(self, 1) as u8, words(self, 2));
        let ret = ret.or(wanted.as_ref().and_then(|w| w.1)).unwrap_or_else(|| self.new_var(ANY));
        let mut params = Vec::with_capacity(count);
        let wants = wanted.as_ref().map(|w| &w.0).filter(|w| w.len() == count);
        for i in 0..count {
            let at = 3 + i * CLOSED_PARAM;
            let ty = self.written(words(self, at + 3) as u8, words(self, at + 4));
            let want = wants.map(|w| w[i]);
            if let (Some(t), Some(w)) = (ty, want) && !self.unify(t, w) {
                let name = (words(self, at), words(self, at + 1));
                self.report("type-mismatch", name, format!("this is given a `{}`, not a `{}`", self.show(w), self.show(t)), None);
            }
            params.push(ty.or(want).unwrap_or_else(|| self.new_var(ANY)));
        }
        let first = self.c.decls.len() as u32;
        let base = self.scope.len();
        for (i, &ty) in params.iter().enumerate() {
            let [s, e, hash, _, _, flags] = std::array::from_fn(|k| words(self, 3 + i * CLOSED_PARAM + k));
            self.declare((s, e), hash, ty, flags & MUT as u32 != 0, true);
            if flags & WILD as u32 != 0 { self.scope.pop(); }
        }
        let tuple = self.tt.compound(Kind::Tuple, &params);
        let number = self.c.inner.len() as u32;
        let planned = number + self.c.passed;
        let known = if self.tt.copying.is_some() { self.tt.known(&Type::Closure(own_closure(planned).0)) } else { ERR };
        if let Some((p, r)) = self.tt.called_as(known) { self.unify(p, tuple); self.unify(r, ret); }
        let t = if known != ERR { known } else {
            self.tt.closures.push(Lambda { params: tuple, ret, kind: None, needed: Calls::Once, wanted: wanted.and_then(|w| w.2), fixed: true, binds: vec![], points, names: None });
            self.tt.closure(own_closure(planned), &[])
        };
        self.c.inner.push(Inner { node: id, planned, ty: t, decls: (first, 0), count: count as u32, moves: n.op != 0, body: n.b, named: false, direct: None, params: n.a + 3, keeps: vec![], flows: vec![] });
        // Its body is a function of its own.
        let outer = (std::mem::replace(&mut self.ret, ret), std::mem::take(&mut self.loops), std::mem::replace(&mut self.owning, false), self.heavy, self.diverges, std::mem::take(&mut self.is_const));
        let r = self.expr(n.b, Exp::Has(ret));
        self.coerce(n.b, r, ret);
        self.p.nodes[n.b as usize].flags |= CF;
        (self.ret, self.loops, self.owning, self.heavy, self.diverges, self.is_const) = outer;
        self.scope.truncate(base);
        self.c.inner[number as usize].decls.1 = self.c.decls.len() as u32;
        self.p.nodes[id as usize].c = number;
        self.c.needs_flow = true;
        self.c.keeps = true;
        t
    }

    /// The name of a function with `count` parameters as a value: a closure that calls it.
    pub(super) fn function_value(&mut self, id: u32, n: Node, name: [u32; NAME], typed: [u32; 2], count: usize, exp: Exp) -> Tv {
        let (s, e) = (name[2], name[3]);
        // What it is given are pointers, which there are none of.
        if { let (q, short) = self.real(name); (&*q, &*short) == (&b"std::ptr"[..], &b"eq"[..]) } {
            self.report("unsupported", (s, e), "`ptr::eq` is only supported in a call; write a closure, as in `|a, b| std::ptr::eq(a, b)`".into(), None);
            return ERR;
        }
        // There are two of each: for an `Option<&T>` and an `Option<&mut T>`.
        if { let (q, short) = self.real(name); name[1] != IN_TYPES && &*q == b"Option" && matches!(&*short, b"cloned" | b"copied") } {
            self.report("ambiguous-method", (s, e), "`Option` has more than one of these; write a closure, as in `|x| x.cloned()`".into(), None);
            return ERR;
        }
        let words = self.p.extra.len() as u32;
        self.p.extra.extend([count as u32, NO_TY as u32, 0]);
        for i in 0..count as u32 { self.p.extra.extend([s, e, i, NO_TY as u32, 0, 0]) }
        let first = self.p.nodes.len() as u32;
        let of = self.key_of(id);
        let args: Vec<u32> = (0..count as u32).map(|i| self.add(Node { kind: K::Path, op: 0, a: s, b: e, c: i, flags: 0, ..n })).collect();
        self.p.extra.extend(name);
        let at = self.p.extra.len() as u32;
        self.p.extra.extend(args);
        if typed[1] > 0 { self.p.extra.extend(typed) }
        let call = self.add(Node { kind: K::Call, op: if typed[1] == 0 { 0 } else { TYPED }, a: n.start, b: at, c: count as u32, flags: CF, ..n });
        self.keys.push((call, iterate::HEAD | of));
        let node = Node { kind: K::Closure, op: 0, a: words, b: call, c: NONE, flags: 0, ..n };
        self.p.nodes[id as usize] = node;
        let outer = std::mem::replace(&mut self.exact, (first, call));
        let calls = self.c.calls.len();
        let t = self.closure(id, node, exp);
        let number = self.node(id).c;
        self.c.inner[number as usize].named = true;
        let names = match self.c.calls[calls..].iter().find(|c| c.node == call) {
            Some(c) => Some((Names::Function(c.sym), c.env.clone())),
            None if self.node(call).kind == K::Call => Some((Names::Function(SymId(self.node(call).a)), vec![])),
            None if self.node(call).kind == K::Method => Some((Names::Method(self.node(call).op), vec![])),
            None if name[1] == IN_TYPES => None,
            None => { let (q, short) = self.real(name); Some((Names::Path([&q[..], b"::", &short[..]].concat().into()), vec![])) }
        };
        // rustc then reports the function itself, or a place of the library.
        if let Some((Names::Function(of), _)) = &names && let Some(Sig::Fn(f)) = self.sigs.signature(*of) && f.tracked {
            self.report("unsupported", (s, e), "a function with `#[track_caller]` is only supported in a call, not as a value; write a closure that calls it, as in `|x| f(x)`".into(), None);
        }
        if let Some(l) = self.tt.as_struct(t).and_then(|s| s.closure) { self.tt.closures[l as usize].names = names }
        self.exact = outer;
        // `!` does not turn into another type here.
        if let Some((_, ret)) = self.tt.called_as(t) && self.c.tys[call as usize] == NEVER && self.res(ret) != NEVER && !self.unify(ret, NEVER) { self.mismatch(call, NEVER, ret, false) }
        t
    }

    /// A closure or function where a pointer to one is wanted.
    pub(super) fn point(&mut self, node: u32, found: Tv, want: Tv) -> bool {
        let (Some((p, r)), Some((params, ret))) = (self.tt.called_as(found), self.tt.called_as(want)) else { return false };
        if !self.unify(p, params) || !self.unify(r, ret) { self.mismatch(node, found, want, false); return false }
        self.tt.pointed.push((found, self.span(node)));
        self.wrap(node, K::Point, want);
        (self.c.needs_flow, self.c.keeps, self.heavy) = (true, true, true);
        true
    }

    /// `f(x)`, where `f` is a value.
    pub(super) fn invoke(&mut self, id: u32, n: Node) -> Tv {
        self.any(n.a, Exp::None);
        self.select();
        let at = self.span(n.a);
        let mut t = self.single(n.a);
        // AssertUnwindSafe implements FnOnce by taking its public field.
        if let Some(s) = self.tt.as_struct(t)
            && instance::is_std(s.sym) && self.sigs.name(s.sym) == "AssertUnwindSafe"
            && !self.is_reference(self.res(self.c.tys[n.a as usize]))
        {
            t = self.res(s.args[0]);
            self.wrap(n.a, K::Field, t);
            self.p.nodes[n.a as usize].b = 0;
            self.c.needs_flow = true;
        }
        // What is called once is moved, and with it the `Box`.
        while let Some(to) = self.tt.boxed(t).filter(|to| self.tt.object_calls(*to) != Some(Calls::Once)).or_else(|| self.tt.shared_target(t)).or_else(|| self.tt.custom_target(t)) {
            if self.is_reference(self.res(self.c.tys[n.a as usize])) { self.star(n.a) }
            self.star(n.a);
            t = if self.is_reference(to) { self.single(n.a) } else { to };
        }
        let t = self.tt.boxed(t).unwrap_or(t);
        // A recursive call exposes its bounds, but invoking the result also
        // needs the closure type when we make the concrete copy.
        if is_param(t) && let Some((of, env, i)) = &self.tt.param(t).hidden
            && let Some((this, own)) = &self.tt.checked && this == of
            && env.iter().zip(own).all(|(a, b)| self.tt.same(*a, *b))
            && self.tt.hiding.get(*i as usize).is_some_and(|v| self.is_unknown(self.res(*v))) {
            self.unknown_type(n.a);
        }
        let found = self.tt.called_as(t).map(|(p, r)| (self.tt.parts(p, Kind::Tuple).to_vec(), r)).or_else(|| self.given_call(t));
        let Some((params, ret)) = found else {
            if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a) } else if t != ERR {
                self.report("not-a-function", at, format!("`{}` is not a function, but a `{}`", self.text(at), self.show(t)), None);
            }
            for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
            return ERR;
        };
        // What leads to it must then lead there to change it. That of a closure is only known at the end, and it is seldom
        // behind something.
        if self.tt.as_struct(t).and_then(|s| s.closure).is_none_or(|i| self.tt.closures[i as usize].kind.is_some()) && self.tt.calls_as(t) == Calls::Changing { self.will_change(n.a) }
        // A `RefMut` leads to it either way.
        else if self.through_guard(self.node(n.a)) { self.will_change(n.a) }
        self.fix_address(n.a);
        if self.tt.is_pointer(self.behind(t)) { self.tt.pointed.push((self.behind(t), at)) }
        self.heavy = true;
        self.c.keeps = true;
        self.pass_types(id, n, (&params, ret), at, Exp::None);
        ret
    }
    /// Is this what a `RefMut` leads to that may be changed?
    #[cold]
    fn through_guard(&self, n: Node) -> bool {
        let Some(c) = self.c.calls.iter().find(|c| n.kind == K::Deref && c.node == n.a) else { return false };
        let guard = c.env.first().and_then(|t| self.tt.as_struct(self.res(*t))).is_some_and(|s| instance::is_std(s.sym) && self.sigs.name(s.sym) == "RefMut");
        let of = self.node(self.node(self.p.extra[self.node(n.a).b as usize]).a);
        guard && (of.kind != K::Path || self.c.decls.get(of.c as usize).is_some_and(|d| d.mutable))
    }
    /// How a value whose type is a parameter can be called, by its bounds.
    fn given_call(&mut self, t: Tv) -> Option<(Vec<Tv>, Tv)> {
        let is: Trait = self.tt.givens.iter().find(|g| instance::calls(g.of).is_some() && self.tt.same(g.args[0], t))?.clone();
        let params = self.tt.parts(self.res(is.args[1]), Kind::Tuple).to_vec();
        let ret = self.tt.project(self.tt.output_of(&is), "Output").ok()?;
        Some((params, ret))
    }
}
