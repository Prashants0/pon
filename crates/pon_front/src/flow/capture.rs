//! What closures keep of the variables around them, and how, as rustc finds that out: each
//! place that the body mentions is kept for itself, no better than the body needs it.
//!
//! The body is walked once to see what it does to the places of others. Then each kept
//! place becomes a variable of the closure, and the closure an expression that takes them. From
//! then on the body is a function of its own.
use super::loans::ALWAYS;
use super::*;
use crate::check::{Hold, Keep, Plan};
use crate::instance::Calls;
use crate::types::Kind as T;
use crate::written::{FIRST, LINK};

/// The walk of a closure's body.
pub(super) struct Within {
    pub(super) number: usize,
    /// It only finds out what the body does to the variables around it.
    pub record: bool,
    /// The lifetime of the closure itself while it is called, if it can be called again.
    env: u32,
    /// The first of the variables that stand for what is kept, and how many there are.
    own: (u32, u32),
    /// The regions of its type, and which of them are new ones for each call.
    slots: Vec<u32>, bound: Vec<u32>,
    /// The first of these lasts at least as long as the second, because a parameter is a reference to it.
    implied: Vec<(u32, u32)>,
    /// In thread::scope the lifetime of the callback is bounded by 'env.
    scope_limit: Option<(u32, u32)>,
    /// What flows between the regions from outside: see `Inner::flows`.
    flows: Vec<(u32, u32, (u32, u32))>,
    /// The nodes in it that name a variable, and the variables that it has to do with, in order.
    nodes: Vec<u32>, pub decls: Vec<u32>,
    pub room: Room,
    /// Something that cannot be moved, which only the first look at it shows.
    pub(super) stuck: Option<Diag>,
}
/// `Flow::path_of` and `Flow::held` with nothing in them, which the next closure can use again.
type Room = (Vec<u32>, Vec<Val>);
impl Within {
    fn new(p: &Parser, c: &Checked, number: usize, record: bool, nodes: &[u32], room: &mut Room) -> Within {
        let i = &c.inner[number];
        let named = nodes.iter().map(|id| p.nodes[*id as usize]).filter(|n| n.kind == K::Path && n.c != NONE).map(|n| n.c);
        let mut decls: Vec<u32> = named.filter(|d| !(i.decls.0..i.decls.1).contains(d)).chain(i.keeps.iter().map(|k| k.decl)).chain(i.decls.0..i.decls.1).collect();
        decls.sort_unstable();
        decls.dedup();
        Within { number, record, nodes: nodes.to_vec(), decls, room: std::mem::take(room), env: NONE, own: (NONE, 0), slots: vec![], bound: vec![], implied: vec![], scope_limit: None, flows: vec![], stuck: None } }
}

/// Find out what each closure of a function keeps, or take that from the plan. Then check their bodies.
pub fn closures(p: &mut Parser, c: &mut Checked, tt: &mut Types, head: Head, plan: Option<&Plan>, first_line: u32) {
    // Those inside others come first, and those that others call.
    let mut order: Vec<usize> = (0..c.inner.len()).collect();
    order.sort_by_key(|k| (p.nodes[c.inner[*k].node as usize].end, usize::MAX - k));
    let (mut names, known_calls, mut room) = (Naming::new(p, c), listed(c), Room::default());
    for k in order {
        names.of[k].sort_unstable();
        // Then only that is told.
        if tt.is_over() { return }
        let i = tt.as_struct(c.inner[k].ty).and_then(|s| s.closure).unwrap_or(0) as usize;
        let known = plan.and_then(|p| p.closures.get(c.inner[k].planned as usize));
        let (keeps, kind) = match known {
            Some(c) => (c.keeps.clone(), c.kind),
            None => {
                let mut f = walk(p, c, tt, head, c.inner[k].body, first_line, true, Some(Within::new(p, c, k, true, &names.of[k], &mut room)), known_calls.clone());
                let (keeps, kind, vague, coarse) = f.found(k);
                let binds = f.binds(k);
                f.give_back(&mut room);
                f.tt.closures[i].binds = binds;
                let stuck = f.within.take().and_then(|w| w.stuck);
                c.coarse.extend(coarse);
                p.diags.extend(stuck);
                if let Some((s, e)) = vague {
                    let m = "this closure takes only a part of a variable here, and the rest of that has a `drop` that must run elsewhere; take the part out before the closure, or name it as in `value.field`";
                    p.diags.push(diag("unsupported", s, e, m.into()));
                }
                (keeps, kind)
            }
        };
        // Those that are given it can only use it as they say.
        let (needed, wanted) = (tt.closures[i].needed, tt.closures[i].wanted.as_ref().map(|w| w.0));
        if kind > needed {
            let (s, _) = c.closure_at(p, k);
            let why = keeps.iter().filter(|k| k.how == if kind == Calls::Once { Hold::Value } else { Hold::Mut }).map(|k| k.at).next().unwrap_or((s, s + 1));
            let what = String::from_utf8_lossy(&p.piece(why.0, why.1)).into_owned();
            let m = if kind == Calls::Once { format!("`{what}` is moved out of the closure here, so that can be called only once, but it is needed more often; use `.clone()`") } else { format!("`{what}` is changed by the closure here, but where the closure is given it may not change anything (`Fn`)") };
            p.diags.push(diag("wrong-closure", why.0, why.1, m));
        }
        // The plan has the kind that is wanted, which does not say this.
        let fixed = known.map_or_else(|| kind == Calls::Shared || keeps.iter().all(|k| k.how != Hold::Value), |c| c.fixed);
        let kind = wanted.unwrap_or(kind).max(kind);
        if kind > needed && p.diags.is_empty() {
            let (s, e) = c.closure_at(p, k);
            let name = |k: Calls| ["Fn", "FnMut", "FnOnce"][k as usize];
            let m = format!("this closure is written where a bound asks for `{}`, so that is all it counts as, but it is needed as `{}` too; put it in a variable first, or ask for `{1}` there", name(kind), name(needed));
            p.diags.push(diag("wrong-closure", s, e, m));
        }
        let l = &mut tt.closures[i];
        (l.kind, l.fixed) = (Some(kind), fixed);
        let before = p.nodes.len() as u32;
        keep(p, c, tt, k, keeps, &names.of[k], names.around[k] != NONE);
        names.of[k].extend((before..p.nodes.len() as u32).filter(|id| is_name(&p.nodes[*id as usize])));
        if plan.is_none() {
            let mut f = walk(p, c, tt, head, c.inner[k].body, first_line, true, Some(Within::new(p, c, k, false, &names.of[k], &mut room)), known_calls.clone());
            f.give_back(&mut room);
            let (diags, flows, keeps) = (f.diags, f.within.map_or(vec![], |w| w.flows), f.keeps);
            p.diags.extend(diags);
            c.keep(p, &keeps);
            c.inner[k].flows = flows;
        }
        names.pass_on(k);
    }
    for (t, at) in std::mem::take(&mut tt.pointed) {
        let t = tt.vars.settle(t);
        let Some((s, i)) = tt.as_struct(t).and_then(|s| Some((s, s.closure?))) else { continue };
        let i = &tt.closures[i as usize];
        let mut types = vec![UNIT];
        types.extend(tt.parts(tt.vars.settle(i.params), T::Tuple));
        if !tt.is_pointer(t) && s.count > 0 {
            let kept = c.inner.iter().find(|i| i.ty == t).and_then(|i| i.keeps.first()).map_or((0, 0), |k| { let d = &c.decls[k.root as usize]; (d.start, d.end) });
            let name = String::from_utf8_lossy(&p.piece(kept.0, kept.1)).into_owned();
            let m = format!("this closure keeps `{name}`, so it cannot be a function pointer; give `{name}` to it as a parameter, or use a type parameter with a bound, as in `fn f<F: Fn(i32) -> i32>(f: F)`");
            p.diags.push(diag("wrong-closure", at.0, at.1, m));
        } else if types.len() > 7 || crate::lower::fits_in(tt, &tt.vars, &types, tt.vars.settle(i.ret), crate::lower::ROOM - 1).is_none() {
            p.diags.push(diag("unsupported", at.0, at.1, "function pointers with so many parameters are not supported; give a struct with all of that".into()));
        }
    }
    for (t, k, at) in std::mem::take(&mut tt.copied) {
        if let Some(known) = crate::instance::known(k) {
            if tt.finds(t, known) { continue }
        } else if matches!(tt.auto_answer(t, tt.auto_trait(k)), crate::traits::Answer::Yes(_)) { continue }
        let m = format!("this closure keeps something that is not `{0}`, so it is not `{0}` itself", tt.sigs.name(k));
        p.diags.push(diag("missing-trait", at.0, at.1, m));
    }
}

/// The place that a node names: the variable, and the steps from there. None if it is no such place.
fn place_of(p: &Parser, c: &Checked, tt: &Types, id: u32) -> Option<(u32, Vec<u32>)> {
    let n = p.nodes[id as usize];
    match n.kind {
        K::Path if n.c != NONE => Some((n.c, vec![])),
        K::Field | K::Deref => {
            let (root, mut steps) = place_of(p, c, tt, n.a)?;
            let t = c.vars.settle(c.tys[n.a as usize]);
            if tt.is_ref(t) || t == REF_STR { steps.push(DEREF) }
            if n.kind == K::Field { steps.push(n.b) }
            Some((root, steps))
        }
        _ => None,
    }
}

fn is_name(n: &Node) -> bool { matches!(n.kind, K::Path | K::Field | K::Deref) }
/// The nodes in each closure that name a place, by number, and the closure around each. What stands in one inside another
/// is only with the inner one until that is done.
struct Naming { of: Vec<Vec<u32>>, around: Vec<u32> }
impl Naming {
    fn new(p: &Parser, c: &Checked) -> Naming {
        let at: Vec<(u32, u32)> = (0..c.inner.len()).map(|k| c.closure_at(p, k)).collect();
        let mut sorted: Vec<u32> = (0..at.len() as u32).collect();
        sorted.sort_by_key(|k| { let (s, e) = at[*k as usize]; (s, u32::MAX - e, *k) });
        let holds = |k: u32, (s, e): (u32, u32)| at[k as usize].0 <= s && e <= at[k as usize].1;
        let (mut around, mut of) = (vec![NONE; at.len()], vec![vec![]; at.len()]);
        let up = |around: &[u32], mut k: u32, of: (u32, u32)| { while k != NONE && !holds(k, of) { k = around[k as usize] } k };
        for w in sorted.windows(2) { around[w[1] as usize] = up(&around, w[0], at[w[1] as usize]) }
        for (id, n) in p.nodes.iter().enumerate().filter(|n| is_name(n.1)) {
            let i = sorted.partition_point(|k| at[*k as usize].0 <= n.start);
            let k = if i == 0 { NONE } else { up(&around, sorted[i - 1], (n.start, n.end)) };
            if k != NONE { of[k as usize].push(id as u32) }
        }
        Naming { of, around }
    }
    /// Closure `k` is done.
    fn pass_on(&mut self, k: usize) {
        let (mut all, to) = (std::mem::take(&mut self.of[k]), self.around[k]);
        if to == NONE { return }
        self.of[to as usize].append(&mut all);
    }
}

/// Those of these nodes, which are all in closure `k`, that name a place of a variable around it.
fn outside(p: &Parser, c: &Checked, tt: &Types, k: usize, nodes: &[u32]) -> Vec<(u32, u32, Vec<u32>)> {
    let first = c.inner[k].decls.0;
    nodes.iter().filter(|id| is_name(&p.nodes[**id as usize])).filter_map(|&id| place_of(p, c, tt, id).filter(|w| w.0 < first).map(|(root, steps)| (id, root, steps))).collect()
}

/// The type at a place, and those on the way there.
fn types_at(c: &Checked, tt: &Types, root: u32, steps: &[u32]) -> Vec<Tv> { tt.types_at(&c.vars, c.decls[root as usize].ty, steps) }

impl Flow<'_, '_, '_> {
    fn give_back(&mut self, room: &mut Room) {
        *room = (std::mem::take(&mut self.path_of), std::mem::take(&mut self.held));
        for &d in self.within.iter().flat_map(|w| &w.decls) {
            if let Some(p) = room.0.get_mut(d as usize) { *p = NONE }
            if let Some(h) = room.1.get_mut(d as usize) { *h = NO }
        }
    }
    /// What the body of closure `k`, which was walked, needs of the variables around it, and where that says less than
    /// can be done, so that it would be seen.
    fn found(&self, k: usize) -> (Vec<Keep>, Calls, Option<(u32, u32)>, Vec<(u32, u32)>) {
        let (nodes, i) = (outside(self.p, self.c, self.tt, k, self.within.as_ref().map_or(&[], |w| &w.nodes)), &self.c.inner[k]);
        let (first, mut vague, mut coarse) = (i.decls.0, None, vec![]);
        let mut all: Vec<Keep> = vec![];
        let loud = |t: Tv| self.tt.is_loud(&self.tt.vars, t);
        for (root, steps, how, at) in self.l.accesses().filter(|a| a.0 < first && a.2 != How::Dead) {
            // Only what the text names can be kept for itself.
            let named = |n: usize| n == 0 || nodes.iter().any(|(id, r, s)| *r == root && (s[..] == steps[..n] || steps[n - 1] == DEREF && s[..] == steps[..n - 1] && (self.is_ref(*id) || self.c.ty(*id) == REF_STR)));
            let n = (0..=steps.len()).rev().find(|n| named(*n)).unwrap_or(0);
            let how = match how { How::Read | How::Length | How::Dead => Hold::Ref, How::Reserve | How::Take | How::Write => Hold::Mut, How::Move => Hold::Value };
            // rustc takes just the field that a pattern is about, but all of an enum or array.
            if n < steps.len() && steps[n] != DEREF {
                let t = types_at(self.c, self.tt, root, &steps[..n])[n];
                let one = self.tt.as_struct(t).map_or(self.tt.kind(t) == Some(T::Tuple), |s| s.variants.is_none() && self.tt.boxed(t).is_none());
                if one && (how == Hold::Value || i.moves) && loud(t) { vague = Some(at) }
                if one { coarse.push(at) }
            }
            all.push(Keep { root, steps: steps[..n].to_vec(), how, at, node: NONE, decl: NONE });
        }
        // What nothing reaches must have its place too.
        for (id, root, steps) in &nodes {
            let covers = |k: &Keep| k.root == *root && (steps.starts_with(&k.steps) || k.steps.len() == steps.len() + 1 && k.steps.starts_with(steps) && k.steps[steps.len()] == DEREF);
            let part = nodes.iter().any(|(up, ..)| up != id && matches!(self.node(*up).kind, K::Field | K::Deref) && self.node(*up).a == *id);
            if !part && !all.iter().any(covers) {
                if i.moves && loud(self.c.ty(*id)) { vague = Some(self.span(*id)) }
                coarse.push(self.span(*id));
                all.push(Keep { root: *root, steps: vec![], how: Hold::Ref, at: self.span(*id), node: NONE, decl: NONE })
            }
        }
        let kind = match all.iter().map(|k| k.how).max() { Some(Hold::Value) => Calls::Once, Some(Hold::Mut) => Calls::Changing, _ => Calls::Shared };
        let mut kept: Vec<Keep> = vec![];
        for mut k in all {
            let types = types_at(self.c, self.tt, k.root, &k.steps);
            // What a `&` leads to stays, so that is all that must be kept of the way there.
            let shared = |n: &usize| k.steps[*n] == DEREF && self.tt.kind(types[*n]) != Some(T::RefMut);
            if k.how == Hold::Ref && let Some(n) = (0..k.steps.len()).rev().find(shared) { k.steps.truncate(n + 1) }
            if i.moves { k.how = Hold::Value }
            // Nor is anything taken out of a `Box`, but all of that.
            if k.how == Hold::Value && let Some(n) = (0..k.steps.len()).position(|n| k.steps[n] == DEREF || self.tt.boxed(types[n]).is_some()) { k.steps.truncate(n) }
            // Nor out of a value with a `drop` of its own.
            if k.how == Hold::Value && !self.tt.is_copy(&self.tt.vars, types[k.steps.len()]) && let Some(n) = (0..k.steps.len()).position(|n| self.tt.as_struct(types[n]).is_some_and(|s| s.marked())) { k.steps.truncate(n) }
            // One that is a part of another goes with that.
            while let Some(j) = kept.iter().position(|o| o.root == k.root && o.steps.iter().zip(&k.steps).all(|(a, b)| a == b)) {
                let o = kept.remove(j);
                if o.how >= k.how { (k.how, k.at) = (o.how, o.at) }
                if o.steps.len() < k.steps.len() { k.steps = o.steps }
            }
            kept.push(k);
        }
        // They go away in the order in which their variables are named, and parts of one in that of the parts.
        if kept.iter().filter(|k| k.how == Hold::Value && loud(self.c.decls[k.root as usize].ty)).count() > 1 {
            let first = |root: u32| nodes.iter().filter(|n| n.1 == root).map(|n| self.node(n.0).start).min();
            kept.sort_by_cached_key(|k| (first(k.root), k.steps.clone()));
        }
        (kept, kind, vague, coarse)
    }

    /// Which lifetimes in the parameters and the result of a closure are new ones for each call.
    fn binds(&mut self, k: usize) -> Vec<u32> {
        let mut all = self.asked(k);
        if !self.c.inner[k].named { return all }
        // Nobody says how it is called.
        if self.tt.as_struct(self.c.inner[k].ty).and_then(|s| s.closure).is_some_and(|i| { let l = &self.tt.closures[i as usize]; l.wanted.is_none() && l.points.is_none() }) { return self.declares(k).unwrap_or(all) }
        if all.iter().all(|b| *b == 0) { return all }
        // A function has only those that it declares itself, and not in a bound.
        let any = self.any_lives(k);
        for (b, any) in all.iter_mut().zip(&any) { if !any { *b = 0 } }
        let taken = all[..any.len().min(all.len())].to_vec();
        for b in all.iter_mut().skip(any.len()) { if !taken.contains(b) { *b = 0 } }
        all
    }
    /// Which lifetimes the function that closure `k` calls declares as new ones for each call.
    fn declares(&mut self, k: usize) -> Option<Vec<u32>> {
        let (mut all, ret) = self.own_lives(k)?;
        let l = self.tt.called_as(self.c.inner[k].ty)?;
        if all.len() != self.slots(l.0) || ret.len() != self.slots(l.1) { return None }
        // One that is only in the result is not new for each call.
        let own = ret.into_iter().map(|r| if all.contains(&r) { r } else { ALWAYS }).collect::<Vec<u32>>();
        all.extend(own);
        Some(all.into_iter().map(|r| if r >= EACH { r - EACH + 1 } else { 0 }).collect())
    }
    /// For each slot of the parameters of the function that closure `k` calls: can that be any lifetime?
    fn any_lives(&mut self, k: usize) -> Vec<bool> {
        let (params, body) = (self.c.inner[k].ty, self.c.inner[k].body);
        let types = self.tt.called_as(params).map_or(vec![], |c| self.tt.parts(self.tt.vars.settle(c.0), T::Tuple).to_vec());
        let n = self.node(body);
        let all = |f: &Self, any: bool| types.iter().flat_map(|t| vec![any; f.slots(*t)]).collect();
        // A built-in method is about one type, but what it borrows can be any reference to that.
        if n.kind == K::Method && n.op < method::BY_VALUE {
            let m = &METHODS[n.op as usize];
            let by_ref = std::iter::once(m.takes != Takes::Value).chain(m.args.iter().map(|a| { use crate::builtin::Arg as A; matches!(a, A::ElemRef | A::Text | A::Slice | A::Vec) }));
            return types.iter().zip(by_ref).flat_map(|(t, any)| (0..self.slots(*t)).map(move |i| any && i == 0)).collect();
        }
        // Those of a variant or a tuple struct are of its type.
        if n.kind != K::Call { return all(self, false) }
        self.own_lives(k).map_or_else(|| all(self, false), |a| a.0.into_iter().map(|r| r >= EACH).collect())
    }
    /// The regions of the parameters and the result of the function that closure `k` calls. From `EACH` on they are those
    /// that it declares itself, and not in a bound.
    fn own_lives(&mut self, k: usize) -> Option<(Vec<u32>, Vec<u32>)> {
        let (t, body) = (self.c.inner[k].ty, self.c.inner[k].body);
        if self.node(body).kind != K::Call { return None }
        let (params, ret) = self.tt.called_as(t)?;
        let types = self.tt.parts(self.tt.vars.settle(params), T::Tuple).to_vec();
        let made = self.call_at(body).map(|c| (c.sym, c.env.clone()));
        let (sym, env) = self.tt.of_trait(made.unwrap_or((SymId(self.node(body).a), vec![])));
        let f = self.tt.sigs.function(sym)?;
        let g = f.generics.as_deref();
        let around = g.and_then(|g| g.around.as_ref()).map_or(0, |a| a.gen_.lives.len());
        let bound = |i: usize| g.is_some_and(|g| {
            let l = crate::written::FIRST + i as Lt;
            let mut met = g.outlives.iter().any(|o| o.0 == l || o.1 == l) || g.lasting.iter().any(|t| t.1 == l);
            for b in &g.bounds { met |= b.of.lives.contains(&l); for t in [&b.ty].into_iter().chain(b.of.parts()) { met |= t.lifetimes().contains(&l) } }
            met
        });
        let hides = g.is_some_and(|g| !g.opaque.is_empty());
        let count = g.map_or(0, |g| g.lives.len());
        let named: Vec<u32> = (0..count).map(|i| if i < around || bound(i) { ALWAYS } else { EACH + i as u32 }).collect();
        let runs: Vec<Vec<u32>> = env.iter().map(|t| vec![ALWAYS; self.slots(*t)]).collect();
        let n = Names { of: sym, env: &env, named: &named, types: &runs, calls: false, own: false, anon: Anon::Each, sound: false, at: (0, 0), hidden: None };
        let elided = self.tt.inside(sym, vec![], |tt| tt.elided(f)).ok();
        self.each = self.each.max(count as u32);
        let (mut out, mut result) = (vec![], ALWAYS);
        let outer = std::mem::replace(&mut self.left_out, hides.then(Vec::new));
        for (i, (p, t)) in f.params.iter().zip(&types).enumerate() {
            let mut run = vec![];
            // The lifetime that the result has if it does not say one.
            let anon = if elided == Some((i, ANON)) { self.each += 1; result = EACH + self.each - 1; Anon::Is(result) } else { Anon::Each };
            if let Some((e, l)) = elided && e == i && l != ANON { result = self.life(l, &named) }
            self.annotate(p, *t, Names { anon, ..n }, &mut run);
            run.resize(self.slots(*t), ALWAYS);
            out.extend(run);
        }
        let (mut last, left_out) = (vec![], std::mem::replace(&mut self.left_out, outer).unwrap_or_default());
        self.annotate(&f.ret, ret, Names { anon: Anon::Is(result), hidden: hides.then_some(&left_out), ..n }, &mut last);
        last.resize(self.slots(ret), ALWAYS);
        Some((out, last))
    }
    /// The same as far as the bound says it, or what is written.
    fn asked(&mut self, k: usize) -> Vec<u32> {
        let i = &self.c.inner[k];
        let Some(l) = self.tt.as_struct(i.ty).and_then(|s| s.closure).map(|i| &self.tt.closures[i as usize]) else { return vec![] };
        let (params, ret) = (l.params, l.ret);
        // The pointer that it becomes is about the same types.
        if let Some(s) = l.points.and_then(|t| self.tt.as_struct(self.tt.vars.find(t))) { return self.tt.closures[s.closure.unwrap_or(0) as usize].binds.clone() }
        let mut all = vec![];
        if let Some((_, by)) = &l.wanted {
            let by = by.clone();
            let Some(of) = self.tt.bound_at(&by) else { return vec![] };
            let of = &*self.tt.filled(of).unwrap_or(std::borrow::Cow::Borrowed(of));
            let types: Vec<Vec<u32>> = by.2.iter().map(|t| vec![ALWAYS; self.slots(*t)]).collect();
            let n = Names { of: by.0, env: &by.2, named: &[ALWAYS; 64], types: &types, calls: true, own: false, anon: Anon::New, sound: false, at: (0, 0), hidden: None };
            self.annotate(&of.args[0], params, n, &mut all);
            let given = of.assoc.first().map(|a| a.1.clone()).unwrap_or_default();
            if all.len() == self.slots(params) { self.annotate(&given, ret, n, &mut all) }
        } else if i.named {
            // It is what the function declares, if anybody can say that.
            let made = self.call_at(i.body).map(|c| (c.sym, c.env.clone()));
            let bits = self.tt.own_lives(self.p, i, made).unwrap_or(0);
            return (0..self.slots(params) + self.slots(ret)).map(|k| if k < 16 { (bits >> (4 * k)) as u32 & 15 } else { 0 }).collect();
        } else {
            let (count, at) = (i.count, i.params as usize);
            let types = self.tt.parts(self.tt.vars.settle(params), T::Tuple).to_vec();
            for q in 0..count as usize {
                let (op, w) = (self.p.extra[at + q * CLOSED_PARAM + 3], self.p.extra[at + q * CLOSED_PARAM + 4]);
                let from = all.len();
                if op == BIG_TY as u32 { let p = self.p; self.written_in(&p.types[w as usize].0, types[q], Anon::Each, false, false, (0, 0), &mut all) }
                all.resize(from + self.slots(types[q]), ALWAYS);
            }
        }
        all.resize(self.slots(params) + self.slots(ret), ALWAYS);
        all.into_iter().map(|r| if r >= EACH { r - EACH + 1 } else { 0 }).collect()
    }

    /// The regions of a closure's body: those of what it keeps, takes and gives, and of the function
    /// around it. Then those of its variables.
    pub(super) fn enter_closure(&mut self, lives: usize) {
        let Some(&mut Within { number: w, record, ref mut own, .. }) = self.within.as_mut() else { return };
        if let Some(k) = self.c.inner[w].keeps.first() { *own = (k.decl, self.c.inner[w].keeps.len() as u32) }
        let first_own = own.0;
        self.l.region(NONE);
        self.l.pool.push(ALWAYS);
        let i = self.c.inner[w].clone();
        let Some(s) = self.tt.as_struct(i.ty) else { self.unknown((0, 0)); return self.dead = true };
        let fields: Vec<Tv> = self.tt.fields_of(s).iter().map(|f| f.ty).collect();
        let l = &self.tt.closures[s.closure.unwrap_or(0) as usize];
        let (params, ret, binds, kind) = (l.params, self.tt.vars.settle(l.ret), l.binds.clone(), l.kind);
        let types = self.tt.parts(self.tt.vars.settle(params), T::Tuple).to_vec();
        self.ret.1 = ret;
        let (kept, taken) = (fields.iter().map(|t| self.slots(*t)).sum::<usize>(), self.slots(params));
        let count = kept + taken + self.slots(ret);
        if lives + self.tt.params.len() + count + 1 > loans::MAX_LIVES {
            if !record { let (s, _) = self.c.closure_at(self.p, w); self.diags.push(diag("unsupported", s, s + 1, "closures with so many lifetimes are not supported".into())) }
            return self.know_nothing();
        }
        let mut slots = vec![];
        let mut each: Vec<(u32, u32)> = vec![];
        for n in 0..count {
            let b = if n < kept { 0 } else { binds.get(n - kept).copied().unwrap_or(0) };
            let param = if n < kept { NONE } else { self.param_at(&types, n - kept).map_or(NONE, |p| i.decls.0 + p) };
            let r = match each.iter().find(|e| e.0 == b) { Some(e) if b != 0 => e.1, _ => self.l.outer(param) };
            if b != 0 { each.push((b, r)) }
            slots.push(r);
        }
        // One that is new for each call can be in a parameter too.
        if self.tt.hides {
            let mut from = 0;
            for t in fields.iter().copied().chain([params, ret]) {
                let run: Vec<u32> = slots[from..from + self.slots(t)].iter().map(|r| if each.iter().any(|e| e.1 == *r) { ALWAYS } else { *r }).collect();
                from += run.len();
                self.hush(t, &run);
            }
        }
        for _ in 0..lives { let r = self.l.outer(NONE); self.lives.push(r) }
        for _ in 0..self.tt.params.len() { let r = self.l.outer(NONE); self.rigid.push(r) }
        let env = self.l.outer(NONE);
        if let Some(w) = &mut self.within {
            if kind != Some(Calls::Once) { w.env = env }
            (w.slots, w.bound) = (slots.clone(), each.iter().map(|e| e.1).collect());
        }
        let implied: Vec<(u32, u32)> = self.implied(params).into_iter().map(|(a, b)| (slots[kept + a], slots[kept + b])).filter(|l| !self.l.is_quiet(l.0)).collect();
        for &(a, b) in &implied { self.l.flow(a, b, (0, 0)) }
        if let Some(w) = &mut self.within {
            w.implied = implied;
            if let [arg] = types.as_slice() && let Some(d) = self.tt.get(self.tt.vars.settle(*arg))
                && d.kind == T::Ref && let Some(s) = self.tt.as_struct(self.tt.vars.settle(d.elem))
                && crate::is_std(s.sym) && self.tt.sigs.name(s.sym) == "Scope"
                && taken == 3 && slots[kept] == slots[kept + 1] && w.bound.contains(&slots[kept])
            {
                w.scope_limit = Some((slots[kept], slots[kept + 2]));
            }
        }
        self.l.allow();
        // Its variables.
        let (held, decls) = self.within.as_mut().map(|w| (std::mem::take(&mut w.room.1), w.decls.clone())).unwrap_or_default();
        self.held = held;
        self.held.resize(self.c.decls.len(), NO);
        for d in decls {
            let decl = &self.c.decls[d as usize];
            let run = |t: &[Tv], from: usize, k: usize| { let at = from + t[..k].iter().map(|t| self.slots(*t)).sum::<usize>(); slots[at..at + self.slots(t[k])].to_vec() };
            let v = if d >= i.decls.0 && d < i.decls.0 + i.count { let r = run(&types, kept, (d - i.decls.0) as usize); self.pooled(&r) }
                else if first_own != NONE && d >= first_own && d < first_own + i.keeps.len() as u32 { let r = run(&fields, 0, (d - first_own) as usize); self.pooled(&r) }
                else if d < i.decls.0 && !record || d >= i.decls.1 { NO }
                else { self.fresh(self.tt.vars.settle(decl.ty), d) };
            self.held[d as usize] = v;
        }
        for d in (i.decls.0..i.decls.0 + i.count).chain(i.keeps.iter().map(|k| k.decl)) { self.scope.push(d) }
        self.ret.0 = self.pooled(&slots[kept + taken..].to_vec());
        if record { return }
        // What is written of the types. rustc asks nothing of those that it takes: whoever calls it must have such a value.
        let mut from = kept;
        for q in 0..=i.count as usize {
            let at = i.params as usize + q * CLOSED_PARAM;
            let (op, w, t) = if q < i.count as usize { (self.p.extra[at + 3], self.p.extra[at + 4], types[q]) } else { (self.p.extra[i.params as usize - 2], self.p.extra[i.params as usize - 1], ret) };
            let n = self.slots(t);
            if op == BIG_TY as u32 && n > 0 {
                let at = self.span(i.node);
                let (p, mut v) = (self.p, vec![]);
                self.written_in(&p.types[w as usize].0, t, Anon::New, q == i.count as usize, q == i.count as usize, (at.0, at.0 + 1), &mut v);
                let v = self.pooled(&v);
                let is = self.pooled(&slots[from..from + n].to_vec());
                self.relate(is, v, t, true, (at.0, at.0 + 1));
                self.relate(v, is, t, true, (at.0, at.0 + 1));
            }
            from += n;
        }
    }
    /// The call `id` has parameters and a result with these regions. If that is all of a closure which stands for a
    /// function by its name, its types are exactly those, and not only ones that fit. A pointer asks for less.
    pub(super) fn itself(&mut self, id: u32, all: Vec<u32>, at: (u32, u32)) {
        let Some(w) = self.within.as_ref().filter(|w| !w.record && !self.dead) else { return };
        let i = &self.c.inner[w.number];
        if !i.named || i.body != id || self.becomes_pointer(i.ty) { return }
        if w.slots.len() != all.len() { return self.involved(at) }
        for (to, from) in w.slots.clone().into_iter().zip(all) { self.l.flow(from, to, at); self.l.flow(to, from, at) }
    }
    /// The same for a constructor or a built-in method: what of a parameter gets into the result has the same lifetimes there.
    pub(super) fn made_itself(&mut self, value: Val) {
        let Some(w) = self.within.as_ref().filter(|w| !w.record && !self.dead && value != NO) else { return };
        let i = &self.c.inner[w.number];
        if !i.named || self.node(i.body).kind == K::Call || self.becomes_pointer(i.ty) { return }
        let (at, params, implied) = (self.span(i.body), w.slots[..w.slots.len() - self.ret.0.n as usize].to_vec(), w.implied.clone());
        for (r, to) in self.regions_of(value).to_vec().into_iter().zip(self.regions_of(self.ret.0).to_vec()) {
            let all = self.sources(r);
            // Not what is only there because it lasts as long as the reference to it, as the `T` of a `&T`.
            for &p in &all { if params.contains(&p) && !implied.iter().any(|l| l.0 == p && l.1 != p && all.contains(&l.1)) { self.l.flow(p, to, at); self.l.flow(to, p, at) } }
        }
    }
    fn becomes_pointer(&self, t: Tv) -> bool { self.tt.as_struct(t).and_then(|s| s.closure).is_some_and(|l| self.tt.closures[l as usize].points.is_some_and(|t| self.tt.is_pointer(self.tt.vars.settle(t)))) }
    /// The parameter that has slot `n` of them all.
    fn param_at(&self, types: &[Tv], mut n: usize) -> Option<u32> {
        for (i, t) in types.iter().enumerate() { let c = self.slots(*t); if n < c { return Some(i as u32) } n -= c }
        None
    }

    /// What flows between the regions of the body from outside is for the function around it to check, but
    /// for the lifetimes that are new ones for each call.
    pub(super) fn check_closure(&mut self) {
        let Some(mut w) = self.within.take() else { return };
        let passed = self.l.passed();
        // What a parameter refers to lasts as long as that reference, so what follows from that and the others needs
        // no check.
        let mut left: Vec<(u32, u32)> = passed.iter().map(|p| (p.0, p.1)).collect();
        let mut follows = vec![false; passed.len()];
        if !w.implied.is_empty() {
            for (k, f) in follows.iter_mut().enumerate() {
                let (this, mut met) = (left[k], vec![left[k].0]);
                left[k] = (NONE, NONE);
                let mut i = 0;
                while i < met.len() && !met.contains(&this.1) {
                    let at = met[i];
                    for (_, to) in left.iter().chain(&w.implied).filter(|e| e.0 == at) { if !met.contains(to) { met.push(*to) } }
                    i += 1;
                }
                *f = this.0 != NONE && this.0 != this.1 && met.contains(&this.1);
                if !*f { left[k] = this }
            }
        }
        for (&(from, to, at), _) in passed.iter().zip(&follows).filter(|p| !p.1) {
            let at = if at == (0, 0) { let s = self.span(self.body).0; (s, s + 1) } else { at };
            let number = |r: u32| [ALWAYS].iter().chain(&w.slots).chain(&self.lives).chain(&self.rigid).position(|s| *s == r).map(|n| n as u32);
            let (code, m) = if from == NONE { ("unsupported", "a reference to a constant is not supported here; use the value itself".into()) }
                else if from == w.env { ("wrong-lifetime", "this refers to what the closure keeps, and that must not leave it, because it can be called again; return a value of its own".into()) }
                else if w.bound.contains(&from) { ("wrong-lifetime", format!("this is borrowed from {}, which lasts only for one call of the closure, and must not leave it", self.param_name(self.l.param_with(from)))) }
                else {
                    // For a lifetime that can be any, only `'static` is enough.
                    // The caller of scope may only pick 'scope within 'env.
                    // The capture must live through that environment, while
                    // loans inside the callback still span its entire body.
                    let to = if let Some((scope, env)) = w.scope_limit && to == scope { env }
                        else if w.bound.contains(&to) || to == w.env { ALWAYS } else { to };
                    if let (Some(a), Some(b)) = (number(from), number(to)) { w.flows.push((a, b, at)); continue }
                    ("unsupported", "the lifetimes in this closure are too involved".into())
                };
            if !self.diags.iter().any(|d| (d.start, d.end) == at) { self.diags.push(diag(code, at.0, at.1, m)) }
        }
        self.within = Some(w);
    }

    /// A closure as a value: what it keeps is taken now.
    pub(super) fn made_closure(&mut self, id: u32, n: Node) -> Val {
        // One with a fault around it may never have been looked at.
        let Some(i) = self.c.inner.get(n.c as usize) else { self.unknown((n.start, n.end)); return NO };
        let parts: Vec<(u32, u32)> = i.keeps.iter().enumerate().map(|(k, keep)| (keep.node, k as u32)).collect();
        let v = self.collect(self.c.ty(id), &parts, (n.start, n.end));
        // Whoever calls it must have such values, but a lifetime from here cannot be `'static` only because of that.
        let (params, count, ty, named) = (i.params as usize, i.count as usize, i.ty, |t: &Type| t.lifetimes().iter().any(|l| (FIRST..LINK).contains(l)));
        for q in 0..count {
            let [s, e, _, op, w] = [0, 1, 2, 3, 4].map(|k| self.p.extra[params + q * CLOSED_PARAM + k]);
            if op != BIG_TY as u32 || !named(&self.p.types[w as usize].0) { continue }
            let t = self.tt.called_as(ty).and_then(|c| self.tt.parts(self.tt.vars.settle(c.0), T::Tuple).get(q).copied());
            let from = self.l.asked();
            self.only_ever = true;
            if let Some(t) = t { self.typed(w, t, NO, (s, e)); }
            self.only_ever = false;
            self.l.only_ever(from, &self.lives);
        }
        let mut all = vec![ALWAYS];
        all.extend(self.regions_of(v));
        if v.n > 0 || !i.flows.is_empty() { all.extend(&self.lives); all.extend(&self.rigid) }
        if !self.dead { for &(a, b, at) in &i.flows { if let (Some(&a), Some(&b)) = (all.get(a as usize), all.get(b as usize)) { self.l.flow(a, b, at) } else { self.unknown(at) } } }
        v
    }

    /// `f(x)`, where `f` is a value.
    pub(super) fn invoke(&mut self, id: u32, n: Node) -> Val {
        let (at, base) = (self.span(n.a), self.borrows.len());
        let of = self.behind_type(self.c.ty(n.a));
        let kind = self.tt.calls_as(of);
        let mut run = NO;
        match kind {
            Calls::Once => {
                let v = if self.is_ref(n.a) { let p = self.behind(n.a, false); self.take_at(&p, of, at, false) } else { self.value(n.a) };
                self.operand(v, of, at);
                run = v;
            }
            kind => {
                let place = self.behind(n.a, kind == Calls::Changing);
                run = if place.val == NO { run } else { place.val };
                self.borrow(place, if kind == Calls::Changing { Kind::Mut } else { Kind::Shared }, at);
            }
        }
        let regions = self.regions_of(run).to_vec();
        self.operands(n, &[]);
        let mut result = NO;
        if self.full && !self.dead {
            let (t, at) = (self.c.ty(id), self.span(id));
            if let Some(s) = self.signature_of(of, &regions) {
                let from = self.invoked(s, base + 1, at);
                if from != NO { result = self.fresh(t, NONE) }
                self.relate(from, result, t, false, at);
            } else { self.involved(at) }
        }
        self.release(base, result, self.span(id));
        self.panics();
        result
    }
    /// The lifetime of the closure, if that is what keeps this variable.
    pub(super) fn keeper(&self, root: u32) -> Option<u32> { self.within.as_ref().filter(|w| w.env != NONE && root.wrapping_sub(w.own.0) < w.own.1).map(|w| w.env) }
}

/// The closure `k` keeps these: each gets an expression that takes it, and a variable in the body. `is_inner`: it stands in
/// another closure.
fn keep(p: &mut Parser, c: &mut Checked, tt: &mut Types, k: usize, mut keeps: Vec<Keep>, names: &[u32], is_inner: bool) {
    let nodes = outside(p, c, tt, k, names);
    let node = |p: &mut Parser, c: &mut Checked, n: Node, t: Tv| { p.nodes.push(n); c.tys.push(t); p.nodes.len() as u32 - 1 };
    let mut fields = vec![];
    for k in &mut keeps {
        let types = types_at(c, tt, k.root, &k.steps);
        let plain = Node { kind: K::Path, op: 0, flags: 0, start: k.at.0, end: k.at.1, a: NONE, b: NONE, c: k.root, depth: 1 };
        let (t, copies) = tt.kept(&c.vars, types[0], &k.steps, k.how);
        // The closure around it must see that only what the reference leads to is needed, not the reference: `&*r` for `r`.
        let (copies, again) = (copies && !is_inner, copies && is_inner);
        let count = k.steps.len() - copies as usize;
        let mut id = node(p, c, plain, types[0]);
        for (i, &s) in k.steps[..count].iter().enumerate() {
            id = node(p, c, if s == DEREF { Node { kind: K::Deref, a: id, c: NONE, ..plain } } else { Node { kind: K::Field, a: id, b: s, c: NONE, ..plain } }, types[i + 1]);
        }
        if again || k.how != Hold::Value && !copies { id = node(p, c, Node { kind: K::Ref, op: if k.how == Hold::Mut { PASS_MUT } else { 0 }, a: id, c: NONE, ..plain }, t) }
        let mut d = c.decls[k.root as usize];
        if k.how != Hold::Value { if !k.steps.contains(&DEREF) { c.decls[k.root as usize].mem = true } (d.mem, d.mutable) = (false, false) }
        (d.ty, d.init, k.node, k.decl) = (t, true, id, c.decls.len() as u32);
        c.decls.push(d);
        fields.push(t);
        // The body looks at the variable instead.
        let own = Node { c: k.decl, ..plain };
        for (id, root, steps) in nodes.iter().filter(|n| n.1 == k.root) {
            let n = p.nodes[*id as usize];
            let own = Node { start: n.start, end: n.end, ..own };
            let place = c.vars.settle(c.tys[*id as usize]);
            if *root != k.root || p.nodes[*id as usize].kind == K::Path && n.c != k.root { continue }
            if *steps == k.steps {
                let passed = if n.kind == K::Path { n.op & PASS_ON } else { 0 };
                p.nodes[*id as usize] = if k.how == Hold::Value { Node { op: if n.kind == K::Path { n.op } else { 0 }, flags: n.flags, ..own } } else {
                    let mut to = node(p, c, own, t);
                    if passed != 0 {
                        to = node(p, c, Node { kind: K::Deref, a: to, c: NONE, ..own }, place);
                        let behind = tt.get(place).map_or(ERR, |d| d.elem);
                        to = node(p, c, Node { kind: K::Deref, a: to, c: NONE, ..own }, c.vars.settle(behind));
                    }
                    Node { kind: if passed != 0 { K::Ref } else { K::Deref }, op: if passed != 0 { n.op & !PASS_ON } else { 0 }, flags: n.flags, a: to, c: NONE, ..own }
                };
                forget(p, n);
            } else if k.steps.len() == steps.len() + 1 && k.steps.starts_with(steps) && k.steps[steps.len()] == DEREF && !nodes.iter().any(|m| p.nodes[m.0 as usize].kind == K::Deref && p.nodes[m.0 as usize].a == *id && m.2 == k.steps) {
                p.nodes[*id as usize] = Node { op: if n.kind == K::Path { n.op } else { 0 }, flags: n.flags, ..own };
                c.tys[*id as usize] = t;
                forget(p, n);
            }
        }
    }
    let list = p.extra.len() as u32;
    p.extra.extend(keeps.iter().map(|k| k.node));
    let i = &mut c.inner[k];
    let n = &mut p.nodes[i.node as usize];
    (n.a, n.b) = (list, keeps.len() as u32);
    i.keeps = keeps;
    tt.keeps(i.ty, &fields);
}
/// What is below a node that has become another names nothing any more.
fn forget(p: &mut Parser, n: Node) {
    let mut n = n;
    while let K::Field | K::Deref = n.kind {
        let below = n.a;
        n = p.nodes[below as usize];
        if n.kind == K::Path { p.nodes[below as usize].c = NONE }
    }
}
