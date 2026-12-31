//! Operators on types that a program gives them to, which are calls of functions of traits.
use super::*;
use crate::instance;
use crate::traits::{Answer, Trait};

impl Checker<'_, '_, '_> {
    /// Is it a declared type or a parameter, or a reference to one?
    fn is_declared(&self, t: Tv) -> bool {
        let mut t = self.res(t);
        while let Some((_, to)) = self.pointee(t) { t = to }
        t >= STRUCT && t < DEF
    }
    /// The answer to whether `args[0]` has the trait of an operator, and what `function` of it gives. What
    /// that says of the types is taken over.
    pub(super) fn operates(&mut self, name: &str, function: &str, args: &[Tv]) -> Option<(SymId, Tv)> {
        let (of, _) = self.sigs.look(&format!("::{name}"), true)?;
        let is = Trait { of, args: args.to_vec() };
        if !matches!(self.tt.attempt(|tt| tt.ask(&is, 0)), Answer::Yes(_)) { return None }
        self.tt.used(of);
        let (sym, _) = self.sigs.look(&format!("::{name}::{function}"), true)?;
        self.tt.ask(&is, 0);
        let gives = self.tt.trait_sig(of).is_some_and(|t| !t.assoc.is_empty());
        let ret = if gives { self.tt.project(is, "Output").unwrap_or(ERR) } else { UNIT };
        self.select();
        Some((sym, ret))
    }
    /// What stands on the right of an operator with `l`, if nothing is known of it: when only one `impl` is there for `l`, it is what that takes.
    pub(super) fn only_operand(&mut self, op: u8, assigns: bool, l: Tv, r: Tv) -> Tv {
        let Some((name, _)) = instance::OPERATORS.get(op as usize) else { return r };
        if let Some((of, _)) = self.sigs.look(&if assigns { format!("::{name}Assign") } else { format!("::{name}") }, true) { self.tt.ask(&Trait { of, args: vec![l, r] }, 0); }
        self.select();
        self.res(r)
    }
    /// The same in a copy: the template knew both sides, and what is a number here need not say of which type it is.
    #[cold]
    pub(super) fn operands_planned(&mut self, id: u32, l: Tv, r: Tv) -> (Tv, Tv) {
        if let Some(p) = self.planned(id) && let [a, b] = &p.env[..] {
            let (a, b) = (self.tt.known(a), self.tt.known(b));
            // What is compared may stand behind references.
            if self.may_follow(r) && self.tt.same(l, a) { self.unify(r, b); } else if self.may_follow(l) && self.tt.same(r, b) { self.unify(l, a); }
        }
        (self.res(l), self.res(r))
    }
    /// The same for something and what stands on its right. As in rustc, that turns into the only type that can stand there,
    /// as an argument does, so a `&mut` is borrowed again. If there are more of them, it is moved as it is. Gives its type too,
    /// and whether it turned into that.
    fn operates_on(&mut self, key: u32, (name, function): (&str, &str), this: Tv, r: (u32, Tv)) -> Option<(SymId, Tv, Tv, bool)> {
        self.numbers_as_planned(key, &[this, r.1]);
        let (this, t) = (self.res(this), self.res(r.1));
        // A copy does what the template did, and a `&mut` that is the right one may be borrowed again.
        if self.plan.is_none() && self.tt.kind(t) != Some(Kind::RefMut) && let Some((sym, ret)) = self.operates(name, function, &[this, t]) { return Some((sym, ret, t, false)) }
        let want = if t < STRUCT { None } else { self.only_right(key, name, this) };
        let t = want.map_or(t, |want| if self.coerce(r.0, t, want) { self.res(want) } else { ERR });
        let (sym, ret) = self.operates(name, function, &[this, t])?;
        Some((sym, ret, t, want.is_some()))
    }
    /// Is there more than one `impl` for a number whose type is still open, as in `v * 2` with `Mul<i32>` and `Mul<u8>`? What
    /// follows may say which one is meant, and if nothing does, it is an `i32` or `f64`.
    pub(super) fn number_waits(&mut self, op: u8, assigns: bool, l: Tv, r: Tv) -> bool {
        if self.last || self.plan.is_some() || l < STRUCT && r < STRUCT { return false }
        let (mut a, mut b) = (self.res(l), self.res(r));
        if op >= CMP { while let (Some(x), Some(y)) = (self.pointee(a), self.pointee(b)) { (a, b) = (x.1, y.1) } }
        if !(self.number_in(b).is_some() && self.is_declared(a) || self.number_in(a).is_some() && self.is_declared(b)) { return false }
        let name = match op { CMP.. if op >= CMP + 2 => "PartialOrd", CMP.. => "PartialEq", _ => instance::OPERATORS[op as usize].0 };
        self.is_ambiguous(if assigns { format!("{name}Assign") } else { name.into() }, a, b)
    }
    fn is_ambiguous(&mut self, name: String, a: Tv, b: Tv) -> bool {
        let Some((of, _)) = self.sigs.look(&format!("::{name}"), true) else { return false };
        matches!(self.tt.attempt(|tt| tt.ask(&Trait { of, args: vec![a, b] }, 0)), Answer::Wait)
    }
    /// The same for `a[i]`, which has to be known at once. Says so.
    #[cold]
    pub(super) fn index_waits(&mut self, n: Node, t: Tv) -> bool {
        let i = self.res(self.c.tys[n.b as usize]);
        if self.number_in(self.base_of(i)).is_none() || !self.is_ambiguous("Index".into(), t, i) { return false }
        self.report("unsupported", self.span(n.b), format!("which `Index` of `{}` this means depends on the type of this number, which is not known yet; write it, as in `1i32`", self.show(t)), None);
        true
    }
    /// In a copy, a number whose type was open has the one that the template found.
    fn numbers_as_planned(&mut self, key: u32, args: &[Tv]) {
        let Some(p) = self.plan else { return };
        let Some(c) = p.calls.iter().find(|c| c.key == key) else { return };
        for (t, is) in args.iter().zip(&c.env) { if let Some((v, _)) = self.number_in(*t) { let is = self.tt.known(is); let is = self.base_of(is); if is < STRUCT { self.unify(v, is); } } }
    }
    fn only_right(&mut self, key: u32, name: &str, this: Tv) -> Option<Tv> {
        if let Some(p) = self.plan { let t = p.calls.iter().find(|c| c.key == key)?.env.get(1)?; return Some(self.tt.known(t)) }
        let (of, _) = self.sigs.look(&format!("::{name}"), true)?;
        if let (Some(k), Some(s)) = (instance::known(of), self.tt.as_struct(this)) && self.tt.derives(s, k) { return None }
        let is = Trait { of, args: vec![this, self.tt.new_var()] };
        if !matches!(self.tt.attempt(|tt| tt.ask(&is, 0)), Answer::Yes(_)) { return None }
        self.tt.ask(&is, 0);
        Some(self.res(is.args[1])).filter(|t| !self.is_unknown(*t))
    }
    /// Make a node a call of a function with these arguments, whose types are right.
    pub(super) fn becomes_call(&mut self, id: u32, sym: SymId, env: Vec<Tv>, args: &[u32]) {
        let at = self.span(id);
        self.p.extra.extend([0, 0, at.0, at.1, 0]);
        let b = self.p.extra.len() as u32;
        self.p.extra.extend(args);
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op, node.b, node.c) = (K::Call, 0, b, args.len() as u32);
        self.c.calls.push(Called { node: id, key: self.key_of(id), sym, env, stars: 0, borrow: None });
        (self.heavy, self.c.needs_flow) = (true, true);
    }
    /// Borrow a value for as long as a call takes.
    pub(super) fn borrow(&mut self, id: u32, kind: Kind) {
        let t = self.res(self.c.tys[id as usize]);
        let t = self.tt.def(kind, t, 0);
        self.wrap(id, K::Ref, t);
        let inner = self.node(id).a;
        if kind == Kind::RefMut { self.will_change(inner) }
        // What `&x` leads to is `x` itself, not a copy: a change must be seen there.
        if let Node { kind: K::Deref, a, .. } = self.node(inner) && let Node { kind: K::Ref, a: of, .. } = self.node(a) && !self.is_reference(self.res(self.c.tys[of as usize])) { self.fix_address(of) }
        self.p.nodes[id as usize].op = LENT | if kind == Kind::RefMut { PASS_MUT } else { 0 };
        if self.tt.is_ref(self.res(self.c.tys[inner as usize])) { self.keep_place(inner) } else { self.fix_address(inner) }
    }

    /// What a `Box`, an owner or guard of the library, or a type of the program leads to.
    pub(super) fn led_to(&mut self, t: Tv) -> Option<Tv> { self.tt.boxed(t).or_else(|| self.tt.shared_target(t)).or_else(|| self.tt.custom_target(t)) }
    /// Does a value lead to a type that must be asked for its `Deref`? In a copy, did it in the template?
    pub(super) fn leads_on(&self, id: u32, at: (u32, u32)) -> bool {
        match self.plan { Some(p) => p.behind.contains(&(at.1, at.0)), None => self.tt.may_lead() && self.tt.may_lead_on(self.tt.last_target(self.c.tys[id as usize])) }
    }
    /// Go through references, pointers of the library and the `Deref` of types of the program and of parameters until
    /// there is a type that has what is looked for, which stands at `at`. False if there is none. A copy takes as many
    /// steps as the template did: what only its own types have does not count.
    pub(super) fn walk(&mut self, id: u32, at: (u32, u32), mut has: impl FnMut(&mut Self, Tv) -> bool) -> bool {
        let key = (at.1, at.0);
        if let Some(p) = self.plan {
            for _ in p.behind.iter().filter(|b| **b == key) { self.star(id) }
            return true;
        }
        let (mut t, mut asked) = (self.tt.last_target(self.c.tys[id as usize]), 0);
        while !has(self, t) {
            let Some(to) = self.tt.custom_target(t) else { return false };
            (t, asked) = (self.tt.last_target(to), asked + 1);
        }
        loop {
            let t = self.res(self.c.tys[id as usize]);
            let asks = self.tt.may_lead_on(t);
            if asks && asked == 0 || !asks && asked == 0 && self.tt.last_target(t) == self.base_of(t) { return true }
            asked -= asks as u32;
            self.star(id);
            self.c.behind.push(key);
        }
    }
    pub(super) fn shared_deref(&mut self, id: u32, base: u32, t: Tv, target: Tv) {
        if self.tt.as_struct(t).is_some_and(|s| instance::is_std(s.sym) && matches!(self.sigs.name(s.sym), "LazyCell" | "LazyLock"))
            && self.operates("Deref", "deref", &[t]).is_none()
        {
            let at = self.span(id);
            let m = format!("`{}` does not implement `Deref`", self.show(t));
            self.report("missing-trait", at, m, None);
            return;
        }
        let sym = instance::std_item("Deref::deref").unwrap().0;
        self.borrow(base, Kind::Ref);
        let call = self.add(self.node(id));
        self.keys.push((call, iterate::HEAD | id));
        self.becomes_call(call, sym, vec![t], &[base]);
        let to = if target == STR { REF_STR } else { self.tt.def(Kind::Ref, target, 0) };
        self.c.tys[call as usize] = to;
        self.gives(call, to);
        let node = &mut self.p.nodes[id as usize];
        // Keep the implicit borrow so a surrounding `let r = &*value`
        // extends the lifetime of value through this generated call.
        (node.kind, node.op, node.a, node.b, node.c, node.flags) = (K::Deref, LENT, call, base, NONE, node.flags | CF);
    }

    /// `a[i]`, or `a[i..j]` with a range `i`, where a trait says what that is: it becomes `*index(&a, i)`.
    /// `t` is the type of `a` without references.
    pub(super) fn overloaded_index(&mut self, id: u32, base: u32, i: u32, t: Tv) -> Option<Tv> {
        let (sym, ret, by, _) = self.operates_on(iterate::HEAD | id, ("Index", "index"), t, (i, self.c.tys[i as usize]))?;
        let env = vec![t, by];
        if self.is_reference(self.res(self.c.tys[base as usize])) { self.star(base) }
        self.borrow(base, Kind::Ref);
        let call = self.add(self.node(id));
        self.keys.push((call, iterate::HEAD | id));
        self.becomes_call(call, sym, env, &[base, i]);
        let b = self.node(call).b as usize;
        self.p.extra[b - NAME + 2] = self.p.bracket(self.node(id));
        let to = self.tt.def(Kind::Ref, ret, 0);
        self.c.tys[call as usize] = to;
        self.gives(call, to);
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.a, node.b, node.c, node.flags) = (K::Deref, call, NONE, NONE, node.flags | CF);
        Some(ret)
    }
    /// Something changes what stands here, so `index_mut` must have found it.
    pub(super) fn will_change(&mut self, mut id: u32) {
        loop {
            let n = self.node(id);
            if !matches!(n.kind, K::Field | K::Index | K::Part | K::Deref) {
                if n.kind != K::Path { self.c.changed.push(id) }
                return;
            }
            if n.kind == K::Deref && let Some(k) = self.c.calls.iter().position(|c| c.node == n.a) && let sym = self.c.calls[k].sym
                && let Some((trait_name, method)) = if instance::std_item("Index::index").is_some_and(|f| f.0 == sym) {
                    Some(("IndexMut", "index_mut"))
                } else if instance::std_item("Deref::deref").is_some_and(|f| f.0 == sym) {
                    Some(("DerefMut", "deref_mut"))
                } else { None } {
                let env = self.c.calls[k].env.clone();
                let Some((sym, _)) = self.operates(trait_name, method, &env) else {
                    let m = format!("this would change a part of a `{}`, for which that needs the trait `{}`", self.show(env[0]), self.tt.show_trait(&Trait { of: instance::std_item(trait_name).map_or(SymId(0), |i| i.0), args: env }));
                    return self.report("missing-trait", (n.start, n.end), m, None);
                };
                self.c.calls[k].sym = sym;
                let base = self.p.extra[self.node(n.a).b as usize];
                // For this, rustc does not wait with the borrow until the call.
                self.p.nodes[base as usize].op = PASS_MUT;
                for i in [base, n.a] { if let Some((_, to)) = self.pointee(self.res(self.c.tys[i as usize])) { self.c.tys[i as usize] = self.tt.def(Kind::RefMut, to, 0) } }
                id = self.node(base).a;
                continue;
            }
            // What a `&` leads to does not change, and `flow` says so.
            if matches!(self.pointee(self.res(self.c.tys[n.a as usize])), Some((Kind::Ref, _))) { return }
            id = n.a;
        }
    }

    /// `l op r`, or `l op= r` if `assigns`, where a trait says what that is. Gives its type.
    pub(super) fn overloaded(&mut self, id: u32, op: u8, assigns: bool, l: (u32, Tv), r: (u32, Tv)) -> Option<Tv> {
        if !self.is_declared(l.1) && !self.is_declared(r.1) { return None }
        let (name, function) = instance::OPERATORS[op as usize];
        let (name, function) = if assigns { (format!("{name}Assign"), format!("{function}_assign")) } else { (name.to_string(), function.to_string()) };
        let (sym, ret, by, _) = self.operates_on(self.key_of(id), (&name, &function), l.1, r)?;
        let env = vec![l.1, by];
        if assigns { self.borrow(l.0, Kind::RefMut) }
        self.becomes_call(id, sym, env, &[l.0, r.0]);
        Some(ret)
    }
    /// The same for `-x` and `!x`.
    pub(super) fn overloaded_unary(&mut self, id: u32, n: Node, t: Tv) -> Option<Tv> {
        if !self.is_declared(t) { return None }
        let (name, function) = if n.kind == K::Neg { ("Neg", "neg") } else { ("Not", "not") };
        let (sym, ret) = self.operates(name, function, &[t])?;
        self.becomes_call(id, sym, vec![t], &[n.a]);
        Some(ret)
    }
    /// What is compared, `id`, turned into something of type `to`, and a `&` will lead to that. Is it `lent` as `&mut`?
    fn becomes_right(&mut self, id: u32, to: Tv, asserts: bool, lent: bool) {
        let (n, have) = (self.node(id), self.res(self.c.tys[id as usize]));
        // An assertion has it behind a `&`, where it cannot be borrowed as `&mut`.
        if asserts && self.plan.is_none() && (self.tt.kind(to) == Some(Kind::RefMut) || lent && self.tt.raw_pointer(to).is_some_and(|p| p.1)) { self.report("immutable-reference", (n.start, n.end), format!("`{}` is a `&mut`, which cannot be passed on in an assertion; use `assert!` with `==`", self.text((n.start, n.end))), None) }
        if n.kind == K::Path && n.op & (PASS_ON | PASS_MUT) == PASS_ON | PASS_MUT {
            // Only this new `&mut` is looked at.
            self.p.nodes[id as usize].op = 0;
            self.star(id);
            self.wrap(id, K::Ref, to);
            self.p.nodes[id as usize].op = PASS_MUT;
        } else if !self.tt.same(self.behind(have), self.behind(to)) {
            // As for `as`. In a block, what others are made of would end too early.
            match n.kind {
                K::Ref => self.c.tys[id as usize] = to,
                K::Path | K::Field | K::Index | K::Deref => { self.wrap(id, K::Block, to); let node = &mut self.p.nodes[id as usize]; (node.c, node.a, node.b) = (node.a, 0, 0) }
                _ => self.report("unsupported", (n.start, n.end), format!("comparing with this as a `{}` is not supported; put it into a `let` of that type first", self.show(to)), None),
            }
        }
    }
    /// A comparison of values of two types, `a` and `b` without the references that both have, that a
    /// trait allows.
    pub(super) fn overloaded_comparison(&mut self, id: u32, op: u8, l: (u32, Tv), mut r: (u32, Tv), (a, mut b): (Tv, Tv)) -> bool {
        if !self.is_declared(a) && !self.is_declared(b) { return false }
        let (name, function) = [("PartialEq", "eq"), ("PartialEq", "ne"), ("PartialOrd", "lt"), ("PartialOrd", "le"), ("PartialOrd", "gt"), ("PartialOrd", "ge")][(op - CMP) as usize];
        let asserts = self.node(id).kind == K::AssertCmp;
        self.numbers_as_planned(if asserts { iterate::HEAD | id } else { self.key_of(id) }, &[a, b]);
        let found = if self.is_reference(self.res(l.1)) { self.operates(name, function, &[a, b]).map(|f| f.0) } else {
            self.operates_on(if asserts { iterate::HEAD | id } else { self.key_of(id) }, (name, function), a, (r.0, b)).map(|(sym, _, t, turned)| {
                let lent = self.tt.kind(self.res(b)) == Some(Kind::RefMut);
                (r.1, b) = (t, t);
                if turned { self.becomes_right(r.0, t, asserts, lent) }
                sym
            })
        };
        let Some(sym) = found else { return false };
        for (node, t, to) in [(l.0, l.1, a), (r.0, r.1, b)] {
            // Another comparison would not need the address of `x` in `&x`.
            if let Node { kind: K::Ref, a: x, .. } = self.node(node) { if self.tt.is_ref(self.res(self.c.tys[x as usize])) { self.keep_place(x) } else { self.fix_address(x) } }
            if self.res(t) == self.res(to) { self.borrow(node, Kind::Ref) } else { let want = self.tt.def(Kind::Ref, to, 0); self.refer(node, t, want, true); }
        }
        let mut call = id;
        if asserts {
            call = self.add(self.node(id));
            self.keys.push((call, iterate::HEAD | id));
            self.c.asserts.push((id, call));
        }
        self.becomes_call(call, sym, vec![a, b], &[l.0, r.0]);
        true
    }
}
