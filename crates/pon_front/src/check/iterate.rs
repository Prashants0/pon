//! `for` over what is no built-in list, range or text: it becomes
//! `match into_iter(head) { mut it => loop { match next(&mut it) { None => break, Some(x) => body } } }`.
use super::*;
use crate::instance;

/// `Node::op` of a Call of a function of the library, whose number is in `a`.
pub const KNOWN: u8 = 0xFB;
/// Which node of those that are made for another one it is, for the plan.
pub const HEAD: u32 = 1 << 30;
pub const NEXT: u32 = 2 << 30;

impl Checker<'_, '_, '_> {
    /// Add a node that is made for the node `of`.
    pub(super) fn add(&mut self, node: Node) -> u32 {
        self.p.nodes.push(node);
        self.c.tys.push(ERR);
        self.p.nodes.len() as u32 - 1
    }
    pub(super) fn add_pattern(&mut self, pat: Pat) -> u32 {
        self.p.pats.push(pat);
        self.c.pats.push(Taken { ty: ERR, refs: 0 });
        self.p.pats.len() as u32 - 1
    }
    /// What the plan calls a node, whose number may differ from copy to copy.
    pub(super) fn key_of(&self, id: u32) -> u32 { if self.keys.is_empty() { id } else { self.keys.iter().find(|k| k.0 == id).map_or(id, |k| k.1) } }
    /// This node is checked, and its type known. Whoever checks it again only finds that.
    pub(super) fn set_aside(&mut self, id: u32) {
        self.ready.push((id, self.node(id)));
        self.p.nodes[id as usize].kind = K::Done;
    }
    pub(super) fn found_done(&mut self, id: u32) -> Tv {
        if let Some(i) = self.ready.iter().rposition(|d| d.0 == id) { self.p.nodes[id as usize] = self.ready.swap_remove(i).1 }
        self.c.tys[id as usize]
    }

    /// A call of a function of the library with one argument.
    pub(super) fn call_known(&mut self, name: &str, arg: u32, (of, key): (u32, u32)) -> u32 {
        let at = self.node(arg);
        let Some((sym, _)) = instance::std_item(name) else { return arg };
        self.p.extra.extend([0, 0, at.start, at.end, 0, arg]);
        let b = self.p.extra.len() as u32 - 1;
        let id = self.add(Node { kind: K::Call, op: KNOWN, a: sym.0, b, c: 1, flags: CF, ..at });
        self.keys.push((id, key | of));
        id
    }
    pub(super) fn known_call(&mut self, id: u32, n: Node, name: [u32; NAME], exp: Exp) -> Tv {
        let Some(f) = self.sigs.function(SymId(n.a)) else { return ERR };
        let callee = match self.planned(id) {
            Some(p) => call::Callee { sym: p.sym, f, env: p.env.iter().map(|t| self.tt.known(t)).collect(), says: vec![] },
            None => {
                // What it is called for, and the associated types of that.
                let env = f.generics.iter().flat_map(|g| &g.types).map(|_| self.tt.new_var()).collect();
                call::Callee { sym: SymId(n.a), f, env, says: vec![] }
            }
        };
        self.pass(id, n, &callee, 0, name, exp)
    }
    /// A range that is no part of a loop or index.
    pub(super) fn range_value(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let name = match (n.a != NONE, n.b != NONE, n.op == range::CLOSED) {
            (true, true, false) => "range", (true, true, true) => "range_inclusive", (true, false, _) => "range_from",
            (false, true, false) => "range_to", (false, true, true) => "range_to_inclusive", (false, false, _) => "range_full",
        };
        let Some((sym, _)) = instance::std_item(name) else { return ERR };
        let ends = [n.a, n.b].into_iter().filter(|e| *e != NONE);
        self.p.extra.extend([0, 0, n.start, n.end, 0]);
        let b = self.p.extra.len() as u32;
        self.p.extra.extend(ends);
        let call = Node { kind: K::Call, op: KNOWN, a: sym.0, b, c: self.p.extra.len() as u32 - b, flags: n.flags | CF, ..n };
        self.p.nodes[id as usize] = call;
        self.known_call(id, call, [0, 0, n.start, n.end, 0], exp)
    }
    /// `x?` for a `ControlFlow` of type `t`: `match x { Continue(v) => v, Break(b) => return Break(b) }`.
    #[cold]
    #[inline(never)]
    pub(super) fn attempt_flow(&mut self, id: u32, n: Node, t: Tv) -> Tv {
        let (sym, args) = { let s = self.tt.as_struct(t).expect("a `ControlFlow`"); (s.sym, s.args.clone()) };
        let mut ret = self.res(self.ret);
        if self.is_unknown(ret) {
            // Only a closure leaves that open.
            let value = self.new_var(ANY);
            let Ok(whole) = self.tt.with(sym, vec![args[0], value]) else { return ERR };
            self.unify(ret, whole);
            ret = whole;
        }
        if ret == ERR { return ERR }
        // As in `attempt`: nothing else needs to say what the value is.
        if let Some(open) = args.get(1).map(|t| self.res(*t)) && is_var(open) && self.tt.vars.state(open) == ANY { self.tt.vars.set(open, ANY_NEVER) }
        let want = self.tt.as_struct(ret).filter(|s| s.sym == sym).map(|s| s.args[0]);
        // Here nothing turns into another type.
        if !want.is_some_and(|w| self.unify(args[0], w)) {
            let m = format!("`?` returns the `Break(..)` of a `{}` from the function, but this one returns `{}`", self.show(t), self.show(ret));
            self.report("bad-try", (n.start, n.end), m, None);
            return ERR;
        }
        let head = self.node(n.a);
        let mut root = head;
        while root.kind == K::Field { root = self.node(root.a) }
        let is_kept = root.kind == K::Path;
        self.set_aside(n.a);
        let name = [head.start, head.end, HIDDEN];
        let node = |kind: K, a: u32| Node { kind, op: 0, a, b: NONE, c: NONE, flags: CF, ..head };
        let way = |c: &mut Self, number: u32| {
            let a = c.p.extra.len() as u32;
            c.p.extra.extend([name[0], name[1], name[2], NONE]);
            let bind = c.add_pattern(Pat { start: name[0], end: name[1], a, b: NONE, c: NONE, kind: P::Bind, flags: 0 });
            let list = c.p.extra.len() as u32;
            c.p.extra.push(bind);
            let pattern = c.add_pattern(Pat { start: name[0], end: name[1], a: list, b: 1, c: number, kind: P::Variant, flags: BUILT });
            (pattern, c.add(Node { a: name[0], b: name[1], c: name[2], flags: 0, ..node(K::Path, 0) }))
        };
        let ((go, value), (stop, broken)) = (way(self, 0), way(self, 1));
        let broken = self.call_known("broken", broken, (id, HEAD));
        let leave = self.add(Node { flags: CF | JUMP, ..node(K::Return, broken) });
        let arms = self.p.extra.len() as u32;
        self.p.extra.extend([go, NONE, value, stop, NONE, leave]);
        // `?` takes all of a variable, not only the part that goes on: `match { x } { .. }`.
        let head = if is_kept { self.add(Node { b: 0, c: n.a, ..node(K::Block, 0) }) } else { n.a };
        let whole = Node { kind: K::Match, op: 0, a: head, b: arms, c: 2, flags: n.flags | CF | JUMP, ..n };
        self.p.nodes[id as usize] = whole;
        self.match_expr(id, whole, Exp::None)
    }
    /// Has the template checked this loop like that?
    pub(super) fn is_planned_loop(&self, id: u32) -> bool { self.plan.is_some_and(|p| p.calls.iter().any(|c| c.key == HEAD | id)) }

    /// Loop over the values that the head gives by itself.
    pub(super) fn for_items(&mut self, id: u32, n: Node) -> Tv {
        let at = n.a as usize;
        let [s, e, hash, _, fs, fe, fhash, more] = std::array::from_fn(|k| self.p.extra[at + k]);
        let head = self.node(n.b);
        if let Exp::Has(t) = { let t = self.any(n.b, Exp::None); Exp::Has(self.res(t)) } {
            // Its variables are still declared if something is wrong.
            if t == ERR { return self.for_body(n, ERR, ERR) }
            if t == NEVER || self.is_unknown(t) { self.unknown_type(n.b); return self.for_body(n, ERR, ERR) }
            self.set_aside(n.b);
            let is = crate::traits::Trait { of: instance::std_item("IntoIterator").map_or(SymId(0), |i| i.0), args: vec![t] };
            if !self.is_open(t) && let crate::traits::Answer::No = self.tt.attempt(|tt| tt.ask(&is, 0)) {
                self.found_done(n.b);
                self.no_loop(n.b, t);
                return self.for_body(n, ERR, ERR);
            }
        }
        let bind = |c: &mut Self, (s, e, hash): (u32, u32, u32), flags: u8| {
            let a = c.p.extra.len() as u32;
            c.p.extra.extend([s, e, hash, NONE]);
            c.add_pattern(Pat { start: s, end: e, a, b: NONE, c: NONE, kind: P::Bind, flags })
        };
        let wild = Pat { start: s, end: e, a: 0, b: 0, c: NONE, kind: P::Wild, flags: 0 };
        // The variables of the loop.
        let mut item = if n.flags & WILD != 0 { self.add_pattern(wild) } else { bind(self, (s, e, hash), if n.flags & MUT != 0 { MUTABLE } else { 0 }) };
        if more & BY_COPY != 0 { item = self.add_pattern(Pat { a: item, kind: P::Ref, ..wild }) }
        // The parser goes by the names of methods: what has one of them may give other items than pairs.
        if fs == s {
            let body = self.node(n.c);
            if n.flags & WILD == 0 && body.kind == K::Block && let bind = self.node(self.p.extra[body.a as usize]) && let both = self.node(bind.b) && both.kind == K::Tuple {
                self.p.nodes[bind.b as usize] = self.node(self.p.extra[both.a as usize + 1]);
            }
        } else if fs != NONE {
            let first = if more & FIRST_WILD != 0 { self.add_pattern(Pat { start: fs, end: fe, ..wild }) } else { bind(self, (fs, fe, fhash), if more & FIRST_MUT != 0 { MUTABLE } else { 0 }) };
            let a = self.p.extra.len() as u32;
            self.p.extra.extend([first, item]);
            item = self.add_pattern(Pat { start: fs, end: e.max(fe), a, b: 2, kind: P::Tuple, ..wild });
        }
        let node = |kind: K, a: u32| Node { kind, op: 0, a, b: NONE, c: NONE, flags: CF, ..head };
        let name = [head.start, head.end, HIDDEN];
        let it = self.add(Node { a: name[0], b: name[1], c: name[2], flags: 0, ..node(K::Path, 0) });
        let it = self.add(Node { op: PASS_MUT, flags: ASG | CF, ..node(K::Ref, it) });
        let next = self.call_known("Iterator::next", it, (id, NEXT));
        let way = |c: &mut Self, name: &[u8], parts: &[u32]| {
            // Its name is nowhere in the text.
            let list = c.p.extra.len() as u32;
            c.p.extra.extend(parts);
            let some = name == b"Some";
            c.add_pattern(Pat { start: s, end: e, a: list, b: parts.len() as u32, c: some as u32, kind: if some { P::Variant } else { P::Path }, flags: BUILT })
        };
        let (none, some) = (way(self, b"None", &[]), way(self, b"Some", &[item]));
        let stop = self.add(Node { b: 0, flags: CF | JUMP, ..node(K::Break, NONE) });
        let arms = self.p.extra.len() as u32;
        self.p.extra.extend([none, NONE, stop, some, NONE, n.c]);
        let choice = self.add(Node { b: arms, c: 2, flags: n.flags & !(WILD | MUT) | CF | JUMP, ..node(K::Match, next) });
        let turns = self.add(Node { op: FOR, flags: n.flags & !(WILD | MUT) | CF, ..node(K::Loop, choice) });
        let it = bind(self, (name[0], name[1], name[2]), MUTABLE);
        let arms = self.p.extra.len() as u32;
        self.p.extra.extend([it, NONE, turns]);
        let from = self.call_known("IntoIterator::into_iter", n.b, (id, HEAD));
        let whole = Node { kind: K::Match, op: 0, a: from, b: arms, c: 1, flags: n.flags & !(WILD | MUT) | CF, ..n };
        self.p.nodes[id as usize] = whole;
        self.match_expr(id, whole, Exp::Has(UNIT))
    }
}
