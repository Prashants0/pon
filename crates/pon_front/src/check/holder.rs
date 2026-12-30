//! The methods of `Option` and `Result`, and other methods that give one.
use super::*;
use builtin::{AS_MUT, COUNT_CHARS, FIRST_CHAR, FROM_DIGIT, FROM_U32, LAST_CHAR, METHODS, NTH_CHAR};

impl Checker<'_, '_, '_> {
    /// `Option` of a type, and so on.
    fn option(&mut self, t: Tv) -> Tv { self.tt.compound(Kind::Option, &[t]) }

    /// The arguments and result of a method of an `Option` or `Result` of type `t`.
    pub(super) fn holder_call(&mut self, id: u32, n: Node, t: Tv, op: u8, at: (u32, u32)) -> Tv {
        let m = &METHODS[op as usize];
        let parts = self.tt.get(t).map_or(vec![], |d| self.tt.parts_of(d).to_vec());
        let (value, error) = (self.res(parts[0]), self.res(parts[parts.len() - 1]));
        self.c.needs_flow = true;
        self.heavy |= m.gives != Gives::Bool;
        if m.args.len() != n.c as usize { self.wrong_count(at, m.args.len(), n.c) }
        let mut given = ERR;
        for i in 0..n.c as usize {
            let a = self.p.extra[n.b as usize + i];
            match m.args.get(i) {
                None => { self.any(a, Exp::None); }
                Some(Arg::Text) => self.argument(a, REF_STR),
                Some(Arg::Any) => {
                    let e = self.expr(a, Exp::None);
                    self.keep(a, self.res(e));
                    given = if e == NEVER { self.new_var(ANY_NEVER) } else { e };
                }
                Some(arg) => {
                    if *arg == Arg::AnyOption { let v = self.new_var(ANY); given = self.option(v) }
                    let want = match arg { Arg::AnyOption => given, Arg::Same => t, _ => value };
                    let e = self.expr(a, Exp::Has(want));
                    self.coerce(a, e, want);
                }
            }
        }
        let kind = if op == AS_MUT { Kind::RefMut } else { Kind::Ref };
        let result = match m.gives {
            Gives::Bool => BOOL,
            Gives::Elem => value,
            Gives::Error => error,
            Gives::Same => t,
            Gives::Given => given,
            Gives::OrError => self.tt.compound(Kind::Result, &[value, given]),
            Gives::SomeElem => self.option(value),
            Gives::SomeError => self.option(error),
            // These lead to where the value is.
            Gives::ElemMut => { self.fix_address(n.a); self.tt.def(Kind::RefMut, value, 0) }
            Gives::Refs => {
                self.fix_address(n.a);
                let parts: Vec<Tv> = parts.iter().map(|p| self.tt.def(kind, *p, 0)).collect();
                self.tt.compound(if parts.len() == 1 { Kind::Option } else { Kind::Result }, &parts)
            }
            Gives::Derefs => match self.tt.get(value) {
                Some(d) if matches!(d.kind, Kind::String | Kind::RefStr) => self.option(REF_STR),
                Some(Def { kind: Kind::Vec, elem, .. }) => { let s = self.tt.def(Kind::Slice, elem, 0); let r = self.tt.def(Kind::Ref, s, 0); self.option(r) }
                _ => return self.no_value_for(op, at, value, "is for an `Option` of a `String` or `Vec`"),
            },
            Gives::Owned => match self.pointee(value) {
                Some((Kind::Ref | Kind::RefMut, inner)) if !self.tt.is_unsized(inner) => {
                    self.require(op, at, inner);
                    self.option(inner)
                }
                _ => return self.no_value_for(op, at, value, if value == REF_STR { "is not needed for a `&str`, which is copied anyway" } else { "is for an `Option` of a reference" }),
            },
            _ => ERR,
        };
        match m.needs {
            Needs::ShowError if parts.len() == 1 => {}
            Needs::ShowError => self.require(op, at, error),
            Needs::NoRef => for p in parts { self.require(op, at, p) },
            Needs::Show | Needs::Default => self.require(op, at, value),
            // A method that all values have.
            _ if op == CLONE => self.require(op, at, t),
            _ => {}
        }
        self.gives(id, result);
        result
    }
    #[cold]
    fn no_value_for(&mut self, op: u8, at: (u32, u32), t: Tv, what: &str) -> Tv {
        if t != ERR {
            let open = self.is_unknown(t);
            let m = if open { "the type of the value must be known here".into() } else { format!("`{}` {what}, and this one is of `{}`", METHODS[op as usize].name, self.show(t)) };
            self.report(if open { "unknown-type" } else { "unknown-method" }, at, m, None);
        }
        ERR
    }
    /// The result of a method may be or hold a reference, for which `flow` must look at all.
    pub(super) fn gives(&mut self, id: u32, t: Tv) {
        if t < VAR || self.c.keeps { return }
        if self.tt.holds(&self.tt.vars, self.res(t)) { (self.c.keeps, self.c.needs_flow) = (true, true) } else if self.is_open(t) { self.late.push(id) }
    }

    /// The `Option` or `Result` that a method gives which is none of theirs.
    pub(super) fn given(&mut self, id: u32, n: Node, gives: Gives, t: Tv, elem: Tv) -> Tv {
        let ranged = n.c == 1 && self.node(self.p.extra[n.b as usize]).kind == K::Range;
        let part = |c: &mut Self, kind| {
            // It leads to where the elements are.
            c.fix_address_of_array(n.a);
            let of = if ranged { c.tt.def(Kind::Slice, elem, 0) } else { elem };
            c.tt.def(kind, of, 0)
        };
        let result = match gives {
            Gives::SomeElem => self.option(elem),
            Gives::SomeSame => self.option(t),
            Gives::SomePart => { let r = part(self, Kind::Ref); self.option(r) }
            Gives::SomePartMut => { let r = part(self, Kind::RefMut); self.option(r) }
            Gives::SomeUsize => self.option(USIZE),
            Gives::SomeU32 => self.option(U32),
            Gives::SomeChar => self.option(CHAR),
            Gives::SomeText => self.option(REF_STR),
            Gives::SomePair => { let two = self.tt.compound(Kind::Tuple, &[REF_STR, REF_STR]); self.option(two) }
            Gives::Found => self.tt.compound(Kind::Result, &[USIZE, USIZE]),
            Gives::Flagged => self.tt.compound(Kind::Tuple, &[t, BOOL]),
            _ => {
                let [ty, count, ..] = self.name_before(n.b);
                let of = if count == 1 { self.written(BIG_TY, ty) } else { None };
                let of = of.unwrap_or_else(|| self.new_var(ANY));
                let error = self.new_var(ANY);
                self.joins.push((id, of, error));
                self.link();
                self.made.push(id);
                self.tt.compound(Kind::Result, &[of, error])
            }
        };
        self.gives(id, result);
        result
    }
    fn fix_address_of_array(&mut self, id: u32) {
        if self.tt.kind(self.behind(self.res(self.c.tys[id as usize]))) == Some(Kind::Array) { self.fix_address(id) }
    }

    /// An index or a range of them, for `get`.
    pub(super) fn place_argument(&mut self, a: u32, range: bool) {
        let n = self.node(a);
        if n.kind != K::Range {
            let t = self.expr(a, Exp::Has(USIZE));
            if !range { self.coerce(a, t, USIZE); return }
            if self.res(t) != ERR { self.report("type-mismatch", (n.start, n.end), "a part of a text is given by a range, as in `s.get(a..b)`".into(), None) }
            return;
        }
        for e in [n.a, n.b] { if e != NONE { let t = self.expr(e, Exp::Has(USIZE)); self.coerce(e, t, USIZE); } }
        // Checking the ends branches.
        self.heavy = true;
        self.p.nodes[a as usize].flags |= [n.a, n.b].iter().fold(0, |all, &e| if e == NONE { all } else { all | self.node(e).flags & CF });
        self.c.tys[a as usize] = UNIT;
    }

    /// `s.chars().next()` and the like, by what is written: the text, and the method of it.
    pub(super) fn of_chars(&self, n: Node) -> Option<(u32, u8)> {
        let chars = self.node(n.a);
        if chars.kind != K::Method || chars.c != 0 { return None }
        let [_, _, s, e, _] = self.name_before(chars.b);
        let [_, _, s2, e2, _] = self.name_before(n.b);
        let op = match self.p.src(s2, e2) { b"next" => FIRST_CHAR, b"last" => LAST_CHAR, b"nth" => NTH_CHAR, b"count" => COUNT_CHARS, _ => return None };
        (self.p.src(s, e) == b"chars").then_some((chars.a, op))
    }

    /// `char::from_u32(n)` and `char::from_digit(n, radix)`, which become methods of the number.
    pub(super) fn char_function(&mut self, id: u32, n: Node, name: &[u8], at: (u32, u32)) -> Option<Tv> {
        let op = match name { b"from_digit" => FROM_DIGIT, b"from_u32" => FROM_U32, _ => return None };
        let count = if op == FROM_DIGIT { 2 } else { 1 };
        if n.c != count { self.wrong_count(at, count as usize, n.c) }
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            let t = self.expr(a, Exp::Has(U32));
            self.coerce(a, t, U32);
        }
        if n.c != count { return Some(ERR) }
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op, node.a, node.b, node.c) = (K::Method, op, self.p.extra[n.b as usize], n.b + 1, count - 1);
        self.heavy = true;
        Some(self.option(CHAR))
    }

    /// `s.parse()` for a type that the compiler cannot read itself: it becomes a call of `T::from_str`.
    fn parse_from(&mut self, id: u32, t: Tv, error: Tv) {
        let (Some((of, _)), Some((sym, Sig::Fn(f)))) = (crate::instance::std_item("FromStr"), crate::instance::std_item("parse_from")) else { return };
        if t == ERR { self.unify(error, ERR); return }
        let (n, at) = (self.node(id), self.span(id));
        self.want_bounds(sym, f.generics.as_ref().map_or(&[], |g| &g.bounds[..]), &[t], at);
        let is = self.tt.project(crate::traits::Trait { of, args: vec![t] }, "Err").unwrap_or(ERR);
        if !self.unify(error, is) { self.mismatch(id, is, error, false) }
        if !self.is_reference(self.res(self.c.tys[n.a as usize])) { self.borrow(n.a, Kind::Ref) }
        self.refer(n.a, self.res(self.c.tys[n.a as usize]), REF_STR, true);
        self.becomes_call(id, sym, vec![t], &[n.a]);
        // In a copy, `t` may be a number.
        if let Some(c) = self.c.calls.last_mut() { c.key |= iterate::HEAD }
        self.select();
    }
    /// The calls of `parse` and `concat` whose result depends on a type that was not known.
    /// Until then rustc does not know it either.
    #[cold]
    pub(super) fn link(&mut self) {
        let mut i = 0;
        while i < self.joins.len() {
            let (id, of, result) = self.joins[i];
            let t = self.res(of);
            if self.is_open(t) || is_var(t) && !self.last { i += 1; continue }
            self.joins.swap_remove(i);
            let concat = self.node(id).op == CONCAT;
            let is = if concat { Some(STRING) } else if self.is_int_var(t) { Some(FAULT) } else if self.is_float(t) { Some(FAULT + 1) } else { fault_of(t) };
            let Some(is) = is else { self.parse_from(id, t, result); continue };
            if !self.unify(result, is) { self.mismatch(id, is, result, false) }
        }
    }
}
