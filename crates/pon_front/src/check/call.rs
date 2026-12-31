//! Calls: which function a name or method stands for, and which types it is used with.
use super::*;
use crate::instance::{self, Calls, is_std};
use crate::traits::{Answer, Trait, Want};
use crate::written::Bound;
use crate::Type;
use std::borrow::Cow;
use std::rc::Rc;

/// A function, and the types that its parameters stand for.
#[derive(Clone)]
pub struct Callee<'s> { pub sym: SymId, pub f: &'s FnSig, pub env: Vec<Tv>, pub says: Vec<(u32, u32)> }
/// The same at a node. That had the number `key` when it was checked. For a method, `stars` is how
/// often the receiver is dereferenced, and `borrow` how it is borrowed after that.
#[derive(Clone, Debug)]
pub struct Called { pub node: u32, pub key: u32, pub sym: SymId, pub env: Vec<Tv>, pub stars: u32, pub borrow: Option<Kind> }

/// What `Box` and `Rc` have under these names is no method, as in `Box::leak(..)`.
const OF_OWNERS: [&str; 9] = ["take", "map", "new", "pin", "leak", "write", "get_mut", "into_inner", "downgrade"];
/// A type that can supply a method, either directly or through a slice.
pub(super) struct ReceiverName<'a> {
    pub name: &'a str,
    pub std: bool,
    pub part: bool,
}

/// A method that fits, and what must be done with the receiver.
struct Pick<'s> { callee: Callee<'s>, stars: u32, borrow: Option<Kind> }

/// What is found out while a generic function is checked, for its copies.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Plan {
    pub calls: Vec<Planned>,
    pub closures: Vec<Kept>,
    /// The types of all variables, if there are closures.
    pub decls: Vec<Type>,
    /// If there are closures, by node, each `if` with some in one of its branches or with variables: how many variables and
    /// closures there are in the first, and in the rest. A copy that does not look at one of them counts them all the same.
    pub ifs: Vec<(u32, [u32; 4])>,
    /// See `Checked`.
    pub lasting: Vec<(u32, u32, bool)>,
    pub behind: Vec<(u32, u32)>,
    /// It is not for copies: the function has no type parameters, but uses something that others hide.
    pub again: bool,
}
/// What is known of a closure.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kept { pub params: Vec<Type>, pub ret: Type, pub keeps: Vec<Keep>, pub kind: Calls, pub fixed: bool }
/// A `Called` whose types are written with the parameters of the function. What is open in them
/// follows from the arguments.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Planned { pub key: u32, pub sym: SymId, pub env: Vec<Type>, pub stars: u32, pub borrow: Option<Kind> }

impl Checked {
    /// The plan for copies of the function that this is about.
    pub fn plan(&self, tt: &Types) -> Plan {
        let planned = |c: &Called| Planned { key: c.key, sym: c.sym, env: c.env.iter().map(|t| tt.write(*t)).collect(), stars: c.stars, borrow: c.borrow };
        let closure = |i: &Inner| {
            let l = &tt.closures[tt.as_struct(i.ty)?.closure? as usize];
            let params = tt.parts(self.vars.settle(l.params), Kind::Tuple).iter().map(|t| tt.write(*t)).collect();
            Some(Kept { params, ret: tt.write(l.ret), keeps: i.keeps.clone(), kind: l.kind?, fixed: l.fixed })
        };
        let decls = if self.inner.is_empty() { vec![] } else { self.decls.iter().map(|d| tt.write(d.ty)).collect() };
        Plan { calls: self.calls.iter().map(planned).collect(), closures: self.inner.iter().filter_map(closure).collect(), decls, ifs: if self.inner.is_empty() { vec![] } else { self.ifs.clone() }, lasting: self.lasting.clone(), behind: self.behind.clone(), again: false }
    }
    /// These nodes must last for ever.
    pub fn keep(&mut self, p: &Parser, nodes: &[u32]) {
        self.lasting.extend(nodes.iter().filter(|id| p.nodes[**id as usize].kind != K::Closure).map(|id| { let n = p.nodes[*id as usize]; (n.start, n.end, n.kind == K::Ref) }));
        self.lasting.sort_unstable();
        self.lasting.dedup();
    }
    /// All types are known now, so each call gets the function that is made for them.
    pub fn settle(&mut self, p: &mut Parser, tt: &mut Types, within: SymId) {
        let mut all: Vec<usize> = (0..self.inner.len()).collect();
        // Those that others keep come first, and so do those inside others.
        all.sort_by_key(|k| (self.closure_at(p, *k).1, usize::MAX - k));
        if tt.copying.is_some() { all.clear() }
        for k in all {
            let i = &self.inner[k];
            let Some(s) = tt.as_struct(i.ty) else { continue };
            let l = &tt.closures[s.closure.unwrap_or(0) as usize];
            let list = |t: &[Tv]| t.iter().map(|t| tt.write(*t)).collect();
            let (params, fields) = (list(tt.parts(self.vars.settle(l.params), Kind::Tuple)), tt.fields_of(s).iter().map(|f| tt.write(f.ty)).collect());
            let made = instance::Closure { within, number: k as u32, params, ret: tt.write(l.ret), fields, kind: l.kind.unwrap_or(Calls::Once), fixed: l.fixed };
            let (n, takes) = (self.closure_at(p, k), made.params.len());
            let sym = tt.sigs.make(instance::Made::Closure(made));
            tt.structs[(i.ty - STRUCT) as usize].sym = sym;
            tt.renamed((i.ty - STRUCT) as usize);
            if takes > 7 { p.diags.push(crate::diag("unsupported", n.0, n.0 + 1, "closures with more than 7 parameters are not supported; group some parameters in a struct or tuple".into())) }
        }
        for c in std::mem::take(&mut self.calls) {
            let n = p.nodes[c.node as usize];
            let Some(sym) = tt.chosen(c.sym, &c.env) else {
                if !tt.is_over() && tt.is_deep(c.sym, &c.env) { tt.goes_on(crate::types::Over::Type) }
                if !tt.blocked && !tt.is_over() {
                    // A copy already has its type arguments. Let unmade()
                    // report a growing chain of calls, not an inference error.
                    let code = if tt.copying.is_some() { "endless-types" } else { "unknown-type" };
                    p.diags.push(crate::diag(code, n.start, n.end, "the types here are too large, or not known".into()));
                }
                continue;
            };
            p.nodes[c.node as usize].a = sym.0;
            self.callees.add(sym);
        }
    }
}

const NO_STR: &str = "this gives a `&mut str` in Rust, which is not supported; use the `String` itself";
impl<'c, 'p, 's> Checker<'c, 'p, 's> {
    // -------------------------------------------- What must hold

    /// Ask again for what was open, as long as that gives something new.
    pub(super) fn select(&mut self) {
        while !(self.tt.wants.is_empty() && self.open.is_empty()) && self.tt.changes.get() != self.seen {
            self.seen = self.tt.changes.get();
            // Most often nothing new is known for the first ones, which may be many.
            let same = self.tt.wants.iter().take_while(|w| self.tt.still_waits(w)).count();
            for mut w in self.tt.wants.split_off(same) {
                if self.tt.still_waits(&w) { self.tt.wants.push(w); continue }
                let before = self.tt.changes.get();
                match self.tt.satisfy(&w, 0) {
                    Answer::Yes(_) => {}
                    Answer::Wait => {
                        w.open = if self.tt.changes.get() == before { self.tt.open_in(&w.is) } else { None };
                        self.tt.wants.push(w)
                    }
                    Answer::No => self.not_satisfied(&w),
                }
            }
            if !self.open.is_empty() { self.look_again(false) }
        }
    }
    #[cold]
    fn not_satisfied(&mut self, w: &Want) {
        if w.is.args.iter().any(|a| self.tt.any(&self.tt.vars, *a, &|t| t == ERR)) { return }
        let is = self.tt.ask(&w.is, 0);
        let m = if let Answer::Yes(_) = is {
            let mut m = format!("`{}` implements `{}`", self.show(w.is.args[0]), self.tt.show_trait(&w.is));
            for (name, t) in &w.assoc {
                let found = self.tt.project(w.is.clone(), name).unwrap_or(ERR);
                m += &if instance::calls(w.is.of).is_some() { format!(", but gives `{}` instead of `{}`", self.show(found), self.show(*t)) } else { format!(", but its `{name}` is `{}` instead of `{}`", self.show(found), self.show(*t)) };
            }
            m
        } else {
            let mut m = self.tt.lacks(&w.is);
            if let Some((params, ret)) = self.tt.called_as(w.is.args[0]) {
                m = format!("a closure is wanted that can be called as `{}`, and this one takes `{}` and gives `{}`", self.tt.show_trait(&w.is), self.show(params), self.show(ret));
            } else if instance::known(w.is.of) == Some(crate::Known::Ord) && self.is_float(self.res(w.is.args[0])) {
                m += ", because NaN is neither less, equal nor greater; compare with `a.total_cmp(&b)`, as in `v.sort_by(|a, b| a.total_cmp(b))`";
            } else if let Some(k) = instance::known(w.is.of) && self.tt.as_struct(self.res(w.is.args[0])).is_some() {
                m += &format!("; derive it with `#[derive({})]`, or write an `impl`", crate::Known::NAMES[k as usize]);
            }
            m
        };
        // What only Pon's library has a trait for, or has no `impl` for yet.
        let ours = is_std(w.is.of) && self.sigs.name(w.is.of) == "List" && self.tt.as_struct(self.res(w.is.args[0])).is_some_and(|s| is_std(s.sym)) || self.tt.owner(self.res(w.is.args[0])).is_some_and(|o| matches!(self.sigs.name(o.0), "Rc" | "Arc")) && self.sigs.name(w.is.of) == "From";
        self.report(if ours { "unsupported" } else { "missing-trait" }, w.at, m, None);
    }
    /// The same, with the errors of `parse`, which may only now be known.
    fn select_all(&mut self) {
        loop {
            self.select();
            let left = self.joins.len();
            if left == 0 { return }
            self.link();
            if self.joins.len() == left { return }
            self.tt.changes.set(self.tt.changes.get() + 1);
        }
    }
    /// All types that can be known are: numbers get the usual ones, and what is still wanted is told.
    pub(super) fn settle_wants(&mut self) {
        self.select_all();
        if !self.cast_wants.is_empty() { self.tt.wants.append(&mut self.cast_wants) }
        if self.tt.wants.is_empty() && self.open.is_empty() { return }
        let asked: Vec<std::cell::Cell<bool>> = self.tt.vars.0.iter().map(|_| false.into()).collect();
        // Too much to look through all of it counts as if they were in there.
        let many = self.tt.wants.iter().flat_map(|w| &w.is.args).fold(false, |many, a| self.tt.any(&self.tt.vars, *a, &|t| { if is_var(t) { asked[(t - VAR) as usize].set(true) } false }) || many);
        for (i, asked) in asked.iter().enumerate() {
            let t = match self.tt.vars.0[i].get() { INT => I32, FLOAT => F64, _ => continue };
            // What nothing is asked of keeps its state, as before.
            if many || asked.get() { self.tt.vars.set(VAR + i as u32, t) }
        }
        for i in 0..self.joins.len() { if let Some((v, t)) = self.number_in(self.joins[i].1) { self.tt.vars.set(v, t) } }
        // All at once, also those within what an operator stands beside, as in `P(2) * 3`.
        let open = std::cell::RefCell::new(vec![]);
        for i in 0..self.open.len() {
            let n = self.node(self.open[i].0);
            for id in [n.a, n.b] { self.tt.any(&self.tt.vars, self.c.tys[id as usize], &|t| { if self.number_in(t).is_some_and(|n| n.0 == t) { open.borrow_mut().push(t) } false }); }
        }
        for v in open.into_inner() { if let Some((v, t)) = self.number_in(v) { self.tt.vars.set(v, t) } }
        self.tt.changes.set(self.tt.changes.get() + 1);
        self.select_all();
        // As in rustc, casts can still say what `*p += 1` is about.
        if !self.casts.is_empty() && self.p.diags.is_empty() && !self.tt.blocked { self.pointer_casts(); self.select_all() }
        if !self.p.diags.is_empty() || self.tt.blocked { return self.tt.wants.clear() }
        if !self.open.is_empty() {
            self.last = true;
            self.look_again(true);
            self.select();
        }
        // A diverging expression whose type was never otherwise fixed falls
        // back to never, which satisfies both auto traits.
        if let Some(w) = std::mem::take(&mut self.tt.wants).into_iter().find(|w| {
            let t = self.res(w.is.args[0]);
            !is_var(t) || self.tt.vars.state(t) != ANY_NEVER || self.tt.auto_trait(w.is.of) == 0
        }) {
            let m = format!("cannot tell the types here: `{}` must have the trait `{}`; write them", self.show(w.is.args[0]), self.tt.show_trait(&w.is));
            self.report("unknown-type", w.at, m, None);
        }
    }

    /// A type without a size can only stand for what says so. And a `&T` with a `T` that turned out to be `str`
    /// is a `&str`.
    #[cold]
    pub(super) fn sizes(&mut self) {
        // What stands behind a `&` is only known now, and `&str` is a type of its own.
        let now = |c: &mut Self, t: Tv| c.tt.rebuilt(t, true).unwrap_or(t);
        for t in 0..self.c.tys.len() { self.c.tys[t] = now(self, self.c.tys[t]) }
        for d in 0..self.c.decls.len() { self.c.decls[d].ty = now(self, self.c.decls[d].ty) }
        for d in 0..self.c.pats.len() { self.c.pats[d].ty = now(self, self.c.pats[d].ty) }
        // Those of other functions have variables of their own.
        for k in 0..self.c.inner.len() {
            let Some(i) = self.tt.as_struct(self.c.inner[k].ty).and_then(|s| s.closure).map(|i| i as usize) else { continue };
            let (params, ret) = (self.tt.closures[i].params, self.tt.closures[i].ret);
            let (params, ret) = (now(self, params), now(self, ret));
            (self.tt.closures[i].params, self.tt.closures[i].ret) = (params, ret);
        }
        if self.plan.is_some() || !self.p.diags.is_empty() { return }
        for i in 0..self.c.calls.len() {
            let c = &self.c.calls[i];
            let Some(g) = self.tt.generics_of(c.sym) else { continue };
            // The first of a function of a trait is `Self`.
            let of_trait = g.around.as_ref().is_some_and(|a| a.this == Type::Param(0) && a.of.is_none());
            let mut env = c.env.clone();
            if of_trait { env[0] = ERR }
            if let Some(t) = self.tt.too_loose(g, &env) { return self.trouble(self.span(self.c.calls[i].node), self.tt.no_size(t)) }
        }
        for i in 0..self.c.tys.len() {
            if self.has_loose_part(self.c.tys[i]) { return self.loose_part(i as u32, self.c.tys[i]) }
        }
    }
    /// Does something in this type have no size that must have one, as in `Vec<str>`?
    pub(super) fn has_loose_part(&self, t: Tv) -> bool {
        let tt = &*self.tt;
        let loose = |t: &Tv| { let t = tt.vars.find(*t); t >= STRUCT && tt.is_unsized(t) };
        tt.any(&tt.vars, t, &|t| match tt.get(t) {
            Some(d) if d.kind.is_compound() => tt.parts_of(d).iter().any(loose),
            Some(d) => matches!(d.kind, Kind::Array | Kind::Slice | Kind::Vec) && loose(&d.elem),
            // Of a trait the first parameter is `Self`, which a `dyn` leaves out.
            None => tt.as_struct(t).is_some_and(|s| s.closure.is_none() && tt.generics_of(s.sym).is_some_and(|g| if s.object { tt.too_loose(g, &[&[UNIT], &s.args[..]].concat()).is_some() } else { tt.too_loose(g, &s.args).is_some() })),
        })
    }
    #[cold]
    pub(super) fn loose_part(&mut self, id: u32, t: Tv) {
        let m = format!("`{}` has a part here that has no fixed size; it can only stand behind a reference", self.show(t));
        self.report("unsized-value", self.span(id), m, None);
    }

    /// The result hides these types from those who call the function, but for what `list` says of them.
    /// Gives the type of the whole result.
    pub fn hide(&mut self, sym: SymId, ret: &Type, at: (u32, u32)) -> Tv {
        let Some(Sig::Fn(FnSig { generics: Some(g), .. })) = self.sigs.signature(sym) else { return ERR };
        let list = &g.opaque;
        self.tt.hiding = list.iter().map(|_| self.tt.new_var()).collect();
        let env = self.tt.frame.env.clone();
        for (i, list) in list.iter().enumerate() {
            for (k, b) in list.iter().enumerate() {
                match self.tt.trait_ref(self.tt.hiding[i], b) {
                    Ok((is, assoc)) => {
                        let by = instance::calls(is.of).map(|_| Rc::new((sym, BY_RESULT + (i << 8) + k, env.clone())));
                        self.tt.wants.push(Want { is, assoc, at, by, open: None });
                    }
                    Err(e) => self.trouble(at, e),
                }
            }
        }
        self.ret = self.tt.resolve(ret, "", At::Fn).unwrap_or(ERR);
        self.ret
    }

    /// The bounds of a declaration must hold for the types that its parameters stand for.
    pub(super) fn want_bounds(&mut self, sym: SymId, bounds: &'s [Bound], env: &[Tv], at: (u32, u32)) {
        if bounds.is_empty() { return }
        self.tt.at = at;
        let r = self.tt.inside(sym, env.to_vec(), |tt| {
            for (i, b) in bounds.iter().enumerate() {
                let this = tt.resolve_unsized(&b.ty)?;
                // Nearly every map asks for that.
                if tt.is_usual_hasher(tt.vars.find(this)) && is_std(sym) && &*b.of.name == "BuildHasher" && b.of.assoc.is_empty() { continue }
                let (is, assoc) = tt.trait_ref(this, &b.of)?;
                let by = instance::calls(is.of).map(|_| Rc::new((sym, i, env.to_vec())));
                tt.wants.push(Want { is, assoc, at, by, open: None });
            }
            Ok(())
        });
        if let Err(e) = r { self.trouble(at, e) }
        self.tt.changes.set(self.tt.changes.get() + 1);
    }

    /// The same for a struct or enum of which a value is made.
    pub(super) fn type_bounds(&mut self, t: Tv, at: (u32, u32)) {
        let Some(s) = self.tt.as_struct(t).filter(|s| !s.args.is_empty() && s.closure.is_none()) else { return };
        let bounds = self.tt.bounds_of(s.sym);
        if bounds.is_empty() { return }
        let (sym, args) = (s.sym, s.args.clone());
        self.want_bounds(sym, bounds, &args, at);
    }

    // -------------------------------------------- Functions by name

    /// Fresh types for the parameters of a function: `around` for those of its `impl` or trait,
    /// and `typed`, an index into the written types and how many, for its own.
    pub(super) fn fresh(&mut self, sym: SymId, f: &'s FnSig, around: Vec<Tv>, typed: [u32; 2], at: (u32, u32)) -> Callee<'s> {
        if !self.tt.frame.std && self.is_drop(sym) { self.report("explicit-drop", at, "`drop` of a value runs by itself when that goes away; to let it go earlier, write `drop(value)`".into(), None) }
        let mut env = around;
        let Some(g) = f.generics.as_deref() else {
            if typed[1] > 0 { self.report("wrong-count", at, format!("`{}` has no type parameters", self.text(at)), None) }
            return Callee { sym, f, env, says: vec![] };
        };
        let own = &g.types[env.len().min(g.types.len())..];
        let named = own.iter().filter(|t| !t.is_empty()).count();
        if typed[1] > 0 && typed[1] as usize != named {
            self.report("wrong-count", at, format!("`{}` has {named} type parameter{}, but {} are given", self.text(at), if named == 1 { "" } else { "s" }, typed[1]), None);
        }
        let mut says = vec![];
        let mut given = typed[0]..if typed[1] as usize == named { typed[0] + typed[1] } else { typed[0] };
        for name in own {
            let number = g.type_of(env.len());
            let t = if name.is_empty() { None } else { given.next().and_then(|i| { if self.says_for(i) { says.push((env.len() as u32, i)) } self.written_as(BIG_TY, i, number, true) }) };
            env.push(t.unwrap_or_else(|| self.tt.new_var()));
        }
        self.want_bounds(sym, &g.bounds, &env, at);
        Callee { sym, f, env, says }
    }

    /// Is this the function of the trait `Drop`, or of an `impl` of it?
    fn is_drop(&self, sym: SymId) -> bool {
        let Some(of) = self.sigs.name(sym).strip_suffix("::drop") else { return false };
        let of = self.sigs.look(&format!("{}{of}", if is_std(sym) { "::" } else { "" }), false);
        let is = match of { Some((t, Sig::Trait(_))) => Some(t), Some((i, Sig::Impl(s))) => self.tt.look_trait(&s.of.name, is_std(i)), _ => None };
        is.and_then(crate::instance::known) == Some(Known::Drop)
    }

    /// What a trait hides in the result is what the `impl` says, if that is known.
    #[cold]
    #[inline(never)]
    pub(super) fn direct(&mut self, c: Callee<'s>) -> Callee<'s> {
        let Some(around) = c.f.generics.as_ref().filter(|g| !g.opaque.is_empty()).and_then(|g| g.around.as_ref()).filter(|a| a.this == Type::Param(0) && a.of.is_none()) else { return c };
        let from = around.gen_.types.len() as u32;
        // Lifetimes that are written for the type or the trait have no place there.
        if c.says.iter().any(|s| s.0 < from || s.0 as usize >= c.env.len()) { return c }
        let Some((sym, env)) = self.tt.direct(c.sym, &c.env) else { return c };
        let Some(f) = self.sigs.function(sym) else { return c };
        let more = env.len() as u32 + from - c.env.len() as u32;
        Callee { sym, f, says: c.says.iter().map(|s| (s.0 + more - from, s.1)).collect(), env }
    }
    /// The types of the parameters and of the result of a function.
    pub(super) fn signature(&mut self, c: &Callee<'s>, at: (u32, u32)) -> (Vec<Tv>, Tv) {
        if c.f.body.is_none() { return (c.f.params.iter().map(|p| self.declared(p)).collect(), self.declared(&c.f.ret)) }
        self.tt.at = at;
        // Within the defining function, a recursive call promises the
        // declared bounds. Its inferred return type is still being checked.
        let recursive = !self.tt.hiding.is_empty() && self.tt.copying.is_none()
            && self.tt.checked.as_ref().is_some_and(|(of, _)| *of == c.sym);
        let owner = if recursive { self.tt.checked.take() } else { None };
        let r = self.tt.inside(c.sym, c.env.clone(), |tt| {
            let params: Result<Vec<Tv>, Trouble> = c.f.params.iter().map(|p| tt.resolve(p, "", At::Fn)).collect();
            Ok((params?, tt.resolve(&c.f.ret, "", At::Fn)?))
        });
        if recursive { self.tt.checked = owner }
        r.unwrap_or_else(|e| { self.trouble(at, e); (vec![ERR; c.f.params.len()], ERR) })
    }

    /// What stands before the last `::` of the name of a value, and the last part, as they would be without `use`.
    pub(super) fn real(&self, name: [u32; NAME]) -> (Cow<'p, [u8]>, Cow<'p, [u8]>) { self.real_in(name, Space::Value) }
    /// The same for a type or a value.
    pub(super) fn real_in(&self, [qs, qe, s, e, _]: [u32; NAME], space: Space) -> (Cow<'p, [u8]>, Cow<'p, [u8]>) {
        let (q, name) = (if qe == IN_TYPES { &b""[..] } else { self.p.src(qs, qe) }, self.p.src(s, e));
        let simple = !self.sigs.has_uses() && self.p.uses.is_empty() && !q.contains(&b':') && !matches!(q, b"crate" | b"self" | b"super");
        if simple || self.tt.frame.std || qe == IN_TYPES { return (q.into(), name.into()) }
        // Without spaces or marks the original spelling needs no cleanup.
        let raw = self.p.raw(if qe == 0 { s } else { qs }, e);
        let mut whole = if raw.iter().all(|c| c.is_ascii_graphic() && *c != b'<') && let Ok(text) = std::str::from_utf8(raw) {
            Cow::Borrowed(text)
        } else {
            // `Name::<>::f` is `Name::f`.
            Cow::Owned(crate::written::path(raw).replace("::<>", ""))
        };
        // The innermost block counts, and in it what is written out.
        let mut near: Vec<_> = self.p.uses.iter().filter(|u| (u.from..u.to).contains(&s)).collect();
        near.sort_by_key(|u| (std::cmp::Reverse(u.from), self.p.src(u.is.at.0, u.is.at.0 + 1) == b"*"));
        for (k, u) in near.iter().enumerate() {
            let (first, rest) = whole.split_once("::").map_or((&*whole, None), |(a, b)| (a, Some(b)));
            let space = if rest.is_some() { Space::Type } else { space };
            let to = if u.is.name.is_empty() {
                let is = |v: &crate::VariantSig| *v.name == *first && (space == Space::Type || v.form != crate::Form::Named);
                if !matches!(self.tt.look(&u.is.path), Some((_, Sig::Struct(s))) if s.variants.iter().flatten().any(is)) { continue }
                format!("{}::{first}", u.is.path)
            } else if *u.is.name == *first {
                let other = |o: &crate::parse::Used| !o.spaces[space as usize];
                if other(u) { continue }
                // Two that a `*` brings hide each other if they are not the same.
                let star = |u: &crate::parse::Used| self.p.src(u.is.at.0, u.is.at.0 + 1) == b"*";
                let twice = |o: &&crate::parse::Used| o.from == u.from && star(o) && o.is.name == u.is.name && !other(o) && self.tt.real(&o.is.path) != self.tt.real(&u.is.path);
                if star(u) && near[k + 1..].iter().any(twice) { return (b""[..].into(), format!("?vague{}{first}", crate::modules::SEP).into_bytes().into()) }
                u.is.path.to_string()
            } else { continue };
            whole = Cow::Owned(if let Some(r) = rest { format!("{to}::{r}") } else { to });
            break;
        }
        let mut real = self.here(&whole, s, space);
        if qe == 0 && real.as_bytes() == name && !name.contains(&b':') { return (q.into(), name.into()) }
        // Beside a module like `std::f64`, which `use` brings, its name still means the type for all that the module has not.
        if let Some(rest) = real.strip_prefix("std::") && (prim(q).is_some() || q == b"str") && rest.strip_prefix(&*String::from_utf8_lossy(q)).and_then(|r| r.strip_prefix("::")).is_some_and(|r| r.as_bytes() == name)
            && crate::names::find(&real).is_none() { real = rest.to_string().into() }
        let (owner, item) = real.rsplit_once("::").unwrap_or(("", &real));
        let keep = |old: &'p [u8], new: &str| if old == new.as_bytes() { Cow::Borrowed(old) } else { Cow::Owned(new.as_bytes().to_vec()) };
        (keep(q, owner), keep(name, item))
    }
    /// The type named before `::`, which may stand in `types`.
    pub(super) fn qualified(&mut self, name: [u32; NAME]) -> Option<Tv> { self.qualified_in(name, Space::Value) }
    pub(super) fn qualified_in(&mut self, name: [u32; NAME], space: Space) -> Option<Tv> {
        let [qs, qe, s, e, _] = name;
        if qe != IN_TYPES {
            let (of, name) = self.real_in(name, space);
            let path = format!("{}::{}", String::from_utf8_lossy(&of), String::from_utf8_lossy(&name));
            if path.starts_with("std::") && let Some(m) = crate::rust_names::lacking(&path) { self.report("unsupported", (if qe == 0 { s } else { qs }, e), m.into(), None); return None }
        }
        if qe != IN_TYPES && (qe == 0 || !self.p.uses.is_empty() || self.tt.modules().is_some() || matches!(self.p.src(qs, qe), b"crate" | b"self")) {
            let (of, last) = self.real_in(name, space);
            if of.is_empty() && last.first() == Some(&b'?') { self.report("unknown-name", (if qe == 0 { s } else { qs }, e), format!("there is no `{}`", self.unknown(name)), None); return None }
            let of = String::from_utf8_lossy(&of).into_owned();
            // At the root, a name that means nothing stays as it is.
            if qe != 0 && self.home(qs).is_some_and(|(m, home)| of.starts_with('?') || m.module(home) == 0) && self.here(of.trim_start_matches(['?', crate::modules::SEP]), qs, Space::Type).starts_with("?module") {
                self.report("unknown-path", (s, e), format!("the module `{}` has no `{}`", self.text((qs, qe)), self.text((s, e))), None);
                return None;
            }
            if of != "Self" { return self.tt.named(&of).map_err(|t| self.trouble((if qe == 0 { s } else { qs }, e), t)).ok() }
        }
        if qe != IN_TYPES { return self.qualifier((qs, qe)) }
        let t = &self.p.types[qs as usize];
        // `<T as Trait>` is about `T`.
        let t = (if let Type::Assoc(a) = &t.0 && a.2.is_empty() { a.0.clone() } else { t.0.clone() }, t.1);
        self.tt.open = (0..t.0.open()).map(|_| self.tt.new_var()).collect();
        self.tt.resolve_unsized(&t.0).map_err(|e| self.trouble(t.1, e)).ok()
    }
    /// Where the part of a path before `::` stands.
    pub(super) fn before(&self, [qs, qe, ..]: [u32; NAME]) -> (u32, u32) { if qe == IN_TYPES { self.p.types[qs as usize].1 } else { (qs, qe) } }

    /// The type, if the path is to a function that makes a `Vec` or a `String` and has another name of the program for that.
    pub(super) fn other_name(&mut self, name: [u32; NAME]) -> Option<Tv> {
        if self.tt.frame.std || name[1] == 0 || !matches!(self.p.src(name[2], name[3]), b"new" | b"with_capacity" | b"from") { return None }
        let of: Box<str> = if name[1] == IN_TYPES { match &self.p.types[name[0] as usize].0 { Type::Of(of) => of.name.clone(), Type::Named(n) => n.clone(), _ => return None } } else {
            let q = self.real(name).0;
            if matches!(&*q, b"" | b"Self" | b"Vec" | b"String") { return None }
            String::from_utf8_lossy(&q).into()
        };
        if !matches!(self.tt.look(&of), Some((_, Sig::Alias(_)))) { return None }
        let before = self.p.diags.len();
        let t = self.qualified(name);
        self.p.diags.truncate(before);
        let t = self.res(t?);
        matches!(self.tt.kind(t), Some(Kind::Vec | Kind::String)).then_some(t)
    }

    /// How many values a function takes that is named by a path, and whether it is a constant instead. None if there is
    /// neither.
    pub(super) fn arity(&mut self, name: [u32; NAME]) -> Option<(usize, bool)> {
        let (q, short) = self.real(name);
        if self.other_name(name).is_some_and(|t| &*short != b"from" || !self.tt.holds(&self.tt.vars, t)) { return Some(((&*short != b"new") as usize, false)) }
        match (&*q, &*short) {
            (b"Vec" | b"String", b"new") => return Some((0, false)),
            (b"Vec" | b"String", b"with_capacity" | b"from") | (b"char", b"from_u32") => return Some((1, false)),
            (b"char", b"from_digit") => return Some((2, false)),
            _ => {}
        }
        // With its type written, as in `Vec::<u8>::new`, or by another name of it.
        let count = match &*short { b"new" => 0, b"with_capacity" => 1, _ => 2 };
        if count < 2 && name[1] != 0 {
            let made = name[1] == IN_TYPES && matches!(self.p.types[name[0] as usize].0, Type::Vec(_) | Type::String) || self.list_named(name, &q).is_some();
            if made { return Some((count, false)) }
        }
        if let Some((_, op)) = self.static_method(name) { return Some((builtin::METHODS[op as usize].args.len() + 1, false)) }
        let (count, blocked) = (self.p.diags.len(), self.tt.blocked);
        let vars = self.tt.vars.0.len();
        let f = self.path_call(name, [0; 2]);
        self.p.diags.truncate(count);
        self.tt.blocked = blocked;
        self.forget(vars);
        f.map(|f| {
            // The array passed to the library is an implementation detail.
            let count = if crate::instance::is_net(f.sym) && self.sigs.name(f.sym) == "Ipv6Addr::new" { 8 } else { f.f.params.len() };
            (count, f.f.is_constant())
        })
    }
    /// What was looked up with variables from `vars` on is looked up once more, and nothing says what these are.
    pub(super) fn forget(&mut self, vars: usize) {
        let wants = std::mem::take(&mut self.tt.wants);
        self.tt.wants = wants.into_iter().filter(|w| !w.is.args.iter().any(|a| self.tt.any(&self.tt.vars, *a, &|t| is_var(t) && (t - VAR) as usize >= vars))).collect();
    }
    /// The built-in method that `Type::name` means, and the type.
    pub(super) fn static_method(&mut self, name: [u32; NAME]) -> Option<(Tv, u8)> {
        if name[1] == 0 { return None }
        let (q, short) = self.real(name);
        let other = if name[1] == IN_TYPES { matches!(&self.p.types[name[0] as usize].0, Type::Assoc(a) if !a.2.is_empty()) }
            else { matches!(self.tt.look(&String::from_utf8_lossy(&q)), Some((_, Sig::Alias(_)))) };
        let known = match name[1] {
            // Another name for a type.
            _ if other => {
                let before = self.p.diags.len();
                let t = self.qualified(name);
                // Who asks next says what is wrong.
                self.p.diags.truncate(before);
                let t = self.res(t?);
                t < PRIMS || t == STRING || t == STR || matches!(self.tt.kind(t), Some(Kind::Vec | Kind::Option | Kind::Result | Kind::Slice))
            }
            IN_TYPES => matches!(self.p.types[name[0] as usize].0, Type::Prim(_) | Type::Vec(_) | Type::Option(_) | Type::Result(_) | Type::String | Type::Str | Type::Slice(_)),
            _ => self.number_type(&q).is_some() || matches!(&*q, b"String" | b"str" | b"Vec" | b"Option" | b"Result"),
        };
        if !known { return None }
        let t = self.qualified(name)?;
        // Unsigned numbers have no `abs`.
        let op = builtin::find(&short, self.groups(t)).filter(|op| *op != builtin::INT_ABS || !is_unsigned(t))?;
        let on = builtin::METHODS[op as usize].on;
        // Those of the text or slice in it have other names.
        let own = match self.tt.kind(t) { Some(Kind::String) => builtin::STRING, Some(Kind::Vec) => builtin::VEC, _ => u16::MAX };
        (on & own != 0 || matches!(op, builtin::LEN | builtin::IS_EMPTY | CLONE | builtin::AS_BYTES | builtin::TO_STRING)).then_some((t, op))
    }
    /// A call of it: the first argument is what it is called on.
    pub(super) fn static_call(&mut self, id: u32, n: Node, name: [u32; NAME], t: Tv, op: u8) -> Tv {
        let (m, at) = (&builtin::METHODS[op as usize], (name[2], name[3]));
        if n.c as usize != m.args.len() + 1 {
            self.wrong_count(at, m.args.len() + 1, n.c);
            for i in 0..n.c { self.any(self.p.extra[(n.b + i) as usize], Exp::None); }
            return ERR;
        }
        let this = self.p.extra[n.b as usize];
        let want = match m.takes {
            builtin::Takes::Value => t,
            builtin::Takes::Look if t == STR => REF_STR,
            builtin::Takes::Look => self.tt.def(Kind::Ref, t, 0),
            builtin::Takes::Change | builtin::Takes::ChangeSlice => self.tt.def(Kind::RefMut, t, 0),
        };
        if want == t { let v = self.expr(this, Exp::Has(t)); self.coerce(this, v, t); } else { self.argument(this, want) }
        let mut call_name = name;
        call_name[2] = n.start;
        // `str::parse::<u8>`: a method keeps the types that are written after its name in place of what is before it.
        if op == builtin::PARSE {
            let i = (n.b + n.c) as usize;
            [call_name[0], call_name[1]] = if n.op == TYPED { [self.p.extra[i], self.p.extra[i + 1]] } else { [0; 2] };
            if call_name[1] > 1 { self.report("wrong-count", at, format!("`parse` has 1 type parameter, but {} are given", call_name[1]), None) }
        }
        self.p.extra.extend(call_name);
        let b = self.p.extra.len() as u32;
        for i in 1..n.c { let a = self.p.extra[(n.b + i) as usize]; self.p.extra.push(a) }
        let node = Node { kind: K::Method, op, a: this, b, c: n.c - 1, ..n };
        self.p.nodes[id as usize] = node;
        if let Some(i) = self.named_type(name, false, t) { self.say(id, vec![(says::BEHIND, i)]) }
        let t = self.single(this);
        self.builtin_call(id, node, t, op, at)
    }

    /// The function `Type::name` or `Trait::name`, if there is one.
    fn path_call(&mut self, name: [u32; NAME], typed: [u32; 2]) -> Option<Callee<'s>> {
        let at = (name[2], name[3]);
        let (q, short) = self.real(name);
        let (q, short) = (String::from_utf8_lossy(&q), &*short);
        if q.is_empty() && name[1] != IN_TYPES {
            let (sym, f) = self.called(name)?;
            return Some(self.fresh(sym, f, vec![], typed, at));
        }
        // A function of the library
        if q.starts_with("std::") && let Some(flat) = crate::names::find(&format!("{q}::{}", String::from_utf8_lossy(short))) && let Some((sym, Sig::Fn(f))) = instance::std_item(flat) {
            return Some(self.fresh(sym, f, vec![], typed, at));
        }
        // `Trait::name(..)` and `<T as Trait>::name(..)`
        let written = if name[1] == IN_TYPES { match &self.p.types[name[0] as usize].0 { Type::Assoc(a) if a.2.is_empty() => Some((a.0.clone(), a.1.clone()?)), _ => None } } else { None };
        // `Trait::<A>::name(..)`
        let given = if name[1] == IN_TYPES && let Type::Of(of) = &self.p.types[name[0] as usize].0 && let Some((_, Sig::Trait(sig))) = self.tt.look(&of.name) && sig.around.gen_.types.len() == of.args.len() + 1 { Some((of.name.clone(), of.args.clone())) } else { None };
        let of = match &written { Some((_, of)) => Some(of.name.clone()), None if given.is_some() => given.as_ref().map(|g| g.0.clone()), None if name[1] == IN_TYPES => None, None => Some((&*q).into()) };
        if let Some((_, of)) = &written && !matches!(self.tt.look(&of.name), Some((_, Sig::Trait(_)))) {
            if let Err(t) = self.tt.trait_named(&of.name) { self.trouble(self.before(name), t) }
            return None;
        }
        if let Some(of) = of && let Some((trait_, Sig::Trait(sig))) = self.tt.look(&of) {
            let mut says = vec![];
            let is = match &written {
                None if let Some((_, all)) = given => {
                    let mut args = vec![self.tt.new_var()];
                    for t in all {
                        self.p.types.push((t, at));
                        let i = self.p.types.len() as u32 - 1;
                        if self.says_for(i) { says.push((args.len() as u32, i)) }
                        let t = self.written_as(BIG_TY, i, None, true).unwrap_or_else(|| self.tt.new_var());
                        args.push(t);
                    }
                    Trait { of: trait_, args }
                }
                Some((this, of)) => {
                    let open = this.open() + of.args.iter().map(Type::open).sum::<usize>();
                    self.tt.open = (0..open).map(|_| self.new_var(ANY)).collect();
                    let this = self.tt.resolve_unsized(this).map_err(|e| self.trouble(self.before(name), e)).ok()?;
                    self.tt.trait_ref(this, of).map_err(|e| self.trouble(self.before(name), e)).ok()?.0
                }
                None => Trait { of: trait_, args: sig.around.gen_.types.iter().map(|_| self.tt.new_var()).collect() },
            };
            let Some((sym, f)) = self.trait_method(trait_, short) else {
                self.report("unknown-function", at, format!("the trait `{of}` has no function `{}`", self.text(at)), None);
                return None;
            };
            let mut c = self.fresh(sym, f, is.args, typed, at);
            c.says.extend(says);
            for (i, t) in written.into_iter().flat_map(|(this, of)| std::iter::once(this).chain(of.args)).enumerate() { if let Some(t) = self.said_type(t, at) { c.says.push((i as u32, t)) } }
            return Some(c);
        }
        let t = self.qualified(name)?;
        let t = self.res(t);
        if t == ERR { return None }
        if matches!(short, b"set" | b"replace" | b"take") && self.in_two_ways(t, short, at) { return None }
        if t != REF_STR && let Some((sym, env)) = self.own_function(t, short) {
            let Some(Sig::Fn(f)) = self.sigs.signature(sym) else {
                self.in_constant = true;
                return None;
            };
            if self.seen(sym) == Seen::ByTrait && self.has_two(t, name) { return None }
            let mut c = self.fresh(sym, f, env, typed, at);
            c.says.extend(self.named_type(name, false, t).map(|i| (says::AROUND, i)));
            return Some(c);
        }
        // `<[T]>::split_off_first(&mut part)`, which the library has in a trait of `&[T]`.
        if self.tt.kind(t) == Some(Kind::Slice) && is_part_off_name(short) {
            for (of, kind) in [("PartOff", Kind::Ref), ("PartOffMut", Kind::RefMut)] {
                let Some(of) = instance::std_item(of).map(|f| f.0) else { continue };
                let Some((sym, f)) = self.trait_method(of, short) else { continue };
                let elem = self.tt.get(t)?.elem;
                let env = vec![self.tt.def(kind, t, 0), elem];
                return Some(self.fresh(sym, f, env, typed, at));
            }
        }
        let mut all = self.of_traits(t, short, at.0);
        if !self.tt.frame.std { all.retain(|a| !self.is_part_off(a.0)) }
        if let [a, b, ..] = &all[..] { self.ambiguous(short, a.0, b.0, at); return None }
        if let Some((of, c)) = all.pop() {
            if short == b"as_mut" && !self.tt.frame.std && matches!(self.tt.kind(t), Some(Kind::String | Kind::Str)) { self.report("unsupported", at, NO_STR.into(), None); return None }
            if self.lacks(t, short, true) { self.lacking(t, short, of, at); return None }
            self.must_be_sure(of, t, short, at);
            let mut c = self.fresh(c.sym, c.f, c.env, typed, at);
            c.says.extend(self.named_type(name, false, t).map(|i| (0, i)));
            return Some(c);
        }
        if self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) && short.first().is_some_and(u8::is_ascii_uppercase) { self.no_variant(t, at, (self.before(name).0, name[3])) } else { self.no_member(t, at, false) }
        None
    }
    /// The functions of this name that `t` has from traits, and those. What a bound says of a parameter goes first.
    fn of_traits(&mut self, t: Tv, name: &[u8], at: u32) -> Vec<(SymId, Callee<'s>)> {
        let mut all = vec![];
        for (trait_, sym, f) in self.traits_with(name, true, at) {
            if !self.is_given(trait_, t) && !self.in_scope(trait_, at) { continue }
            let Some(sig) = self.tt.trait_sig(trait_) else { continue };
            let args: Vec<Tv> = std::iter::once(t).chain((1..sig.around.gen_.types.len()).map(|_| self.tt.new_var())).collect();
            let is = Trait { of: trait_, args: args.clone() };
            if let Answer::No = self.tt.attempt(|tt| tt.ask(&is, 0)) { continue }
            all.push((trait_, Callee { sym, f, env: args, says: vec![] }));
        }
        if all.iter().any(|a| self.is_given(a.0, t)) { all.retain(|a| self.is_given(a.0, t)) }
        all
    }
    /// Has `t` a function of this name from a trait of the program, next to the built-in one from a trait?
    pub(super) fn has_two(&mut self, t: Tv, [_, _, s, e, _]: [u32; NAME]) -> bool {
        let name = self.p.src(s, e);
        let of_trait = std::str::from_utf8(name).is_ok_and(of_a_trait);
        debug_assert!(!of_trait || !self.tt.frame.std || crate::instance::library_calls(std::str::from_utf8(name).unwrap()));
        if !of_trait || is_float_ty(t) && matches!(name, b"max" | b"min" | b"clamp") || !self.sigs.own_traits_with(std::str::from_utf8(name).unwrap_or(""), self.tt.tests) { return false }
        self.program_has(t, name, (s, e))
    }
    pub(super) fn program_has(&mut self, t: Tv, name: &[u8], at: (u32, u32)) -> bool {
        let Some((of, _)) = self.of_traits(t, name, at.0).into_iter().find(|a| !is_std(a.0)) else { return false };
        self.both(name, of, at);
        true
    }
    fn both(&mut self, name: &[u8], of: SymId, at: (u32, u32)) {
        let m = format!("`{0}` is a function of the trait `{1}` and of one of the standard library, which this type both has; write which one, as in `{1}::{0}(..)`", String::from_utf8_lossy(name), self.sigs.name(of));
        self.report("ambiguous-method", at, m, None);
    }
    fn ambiguous(&mut self, name: &[u8], a: SymId, b: SymId, at: (u32, u32)) {
        let m = format!("`{}` is a function of the traits `{}` and `{}`, which this type both has; write which one, as in `Trait::{0}(..)`", String::from_utf8_lossy(name), self.sigs.name(a), self.sigs.name(b));
        self.report("ambiguous-method", at, m, None);
    }
    /// Who sees a function of the library: `pub fn`, `pub(crate) fn` for one that Rust has in a trait, or `fn`.
    fn seen(&self, sym: SymId) -> Seen {
        let Some(text) = self.sigs.function(sym).and_then(|f| f.body.as_ref()).filter(|_| is_std(sym)).map(|b| &*b.text) else { return Seen::All };
        let Some(i) = text.find("fn ") else { return Seen::All };
        if text[..i].contains("pub(") { Seen::ByTrait } else if text[..i].contains("pub ") { Seen::All } else { Seen::No }
    }
    /// Has what this type leads to a method of this name in Rust, which the library here has for this type?
    fn is_led(&self, of: &str, name: &str) -> bool {
        let to = match of {
            "PathBuf" => "Path", "OsString" => "OsStr",
            "String" => return name.starts_with("make_ascii_"),
            "Box" => return matches!(name, "into_vec" | "into_string" | "into_boxed_bytes" | "into_path_buf"),
            _ => return false,
        };
        self.sigs.look(&format!("::{to}::{name}"), true).is_some_and(|f| self.seen(f.0) == Seen::All)
    }
    /// How to call a function of this name that only what `t` leads to has.
    pub(super) fn has_led(&mut self, t: Tv, name: &[u8]) -> Option<String> {
        if self.own_function(t, name).is_some() { return None }
        self.own_or_led(t, name, true)?;
        let shown = String::from_utf8_lossy(name);
        let to = match self.tt.get(t) {
            Some(d) if matches!(d.kind, Kind::Vec | Kind::Array) => format!("<[{}]>", self.show(d.elem)),
            Some(d) if d.kind == Kind::String && !shown.starts_with("make_ascii_") => "str".into(),
            _ => match &*self.show(t) { "PathBuf" => "Path".into(), "OsString" => "OsStr".into(), _ => return Some(format!("call it as a method, `x.{shown}(..)`")) },
        };
        Some(format!("call it as a method, `x.{shown}(..)`, or write `{to}::{shown}(..)`"))
    }
    /// Say that Rust has this function of `LocalKey` once for a `Cell` and once for a `RefCell`, if it is not known which one is in it.
    #[cold]
    pub(super) fn in_two_ways(&mut self, t: Tv, name: &[u8], at: (u32, u32)) -> bool {
        if self.tt.frame.std || !matches!(name, b"set" | b"replace" | b"take") { return false }
        let Some(of) = self.tt.as_struct(t).filter(|s| is_std(s.sym) && self.sigs.name(s.sym) == "LocalKey").map(|s| s.args[0]) else { return false };
        if !is_var(self.res(of)) { return false }
        let name = String::from_utf8_lossy(name);
        self.report("ambiguous-method", at, format!("`LocalKey::{name}` can be that of a `Cell` or that of a `RefCell`; write which one, as in `LocalKey::<Cell<_>>::{name}`"), None);
        true
    }
    /// Something in an `impl` block of this type itself, and what the parameters of that stand for.
    pub(super) fn own_function(&mut self, t: Tv, name: &[u8]) -> Option<(SymId, Vec<Tv>)> { self.own_or_led(t, name, false) }
    /// `led`: also one that Rust has only for what this type leads to.
    fn own_or_led(&mut self, t: Tv, name: &[u8], led: bool) -> Option<(SymId, Vec<Tv>)> {
        let t = self.res(t);
        if self.tt.is_object(t) {
            // What `impl dyn Any + Send` of the library has.
            if let Some(s) = self.tt.as_struct(t).filter(|s| is_std(s.sym)) {
                let marks: String = [(crate::types::SEND, "+Send"), (crate::types::SYNC, "+Sync")].iter().filter(|m| s.markers & m.0 != 0).map(|m| m.1).collect();
                let own = std::str::from_utf8(name).ok().and_then(|n| self.sigs.look(&format!("::{}{marks}::{n}", self.sigs.name(s.sym)), true));
                if let Some((sym, Sig::Fn(f))) = own && f.generics.as_ref().is_some_and(|g| g.around.as_ref().is_some_and(|a| a.of.is_none() && matches!(a.this, Type::Dyn(_)))) && self.seen(sym) == Seen::All { return Some((sym, vec![])) }
            }
            let mut all = vec![];
            for is in self.tt.object_traits(t) { if !self.tt.frame.std && is_std(is.of) && self.sigs.name(is.of) == "ErrorKey" { continue } if let Some((sym, _)) = self.trait_method(is.of, name) { all.push((sym, is.args)) } }
            // If there are several, nobody can tell which one is meant.
            return if all.len() == 1 { all.pop() } else { None };
        }
        if let Some(s) = self.tt.as_struct(t) && !is_std(s.sym) && s.args.is_empty() { return self.member(t, name).map(|f| (f.0, vec![])) }
        let name = std::str::from_utf8(name).ok()?;
        for ReceiverName { name: owner, std, part: slice } in self.kind_names(t) {
            if slice && !led && !self.tt.frame.std && matches!(self.tt.kind(t), Some(Kind::Vec | Kind::Array | Kind::String)) { continue }
            // Those of texts are others than those of lists.
            let texts = std && owner == "[]" && matches!(name, "join" | "concat") && self.has_texts(t);
            let full = [owner, "::", name, if texts { "_texts" } else { "" }].concat();
            let Some((sym, sig)) = (if std { instance::std_item(&full) } else { self.sigs.lookup(&full) }) else { continue };
            if std && !texts && !self.tt.frame.std && self.seen(sym) == Seen::No && !(led && self.is_led(owner, name)) { continue }
            // One for certain types that is private here may stand beside one for others that is not.
            let hidden = |c: &Self, s: SymId| !std && c.tt.is_hidden(s);
            let Some(mut around) = crate::block_of(sig) else { return Some((sym, vec![])).filter(|f| !hidden(self, f.0)) };
            // Most of the library's are for all types of a kind: `impl<K, V, S> HashMap<K, V, S>`. Then these are known at once.
            if std && let Some(env) = self.tt.args_as(&around.this, around.gen_.types.len(), t, slice) { return Some((sym, env)) }
            let mut sym = sym;
            let twins = if std { vec![] } else { self.sigs.twins(self.sigs.name(sym)) };
            if !twins.is_empty() {
                let mut all: Vec<_> = std::iter::once((sym, around)).chain(twins).filter(|a| self.tt.attempt(|tt| tt.opened(a.0, a.1).is_some_and(|o| tt.unify(o.1, t)))).collect();
                // If there are several, rustc does not choose either.
                if all.len() > 1 { return None }
                (sym, around) = all.pop()?;
            }
            if hidden(self, sym) { return None }
            let env: Vec<Tv> = around.gen_.types.iter().map(|_| self.tt.new_var()).collect();
            let this = self.tt.inside(sym, env.clone(), |tt| tt.resolve_unsized(&around.this)).ok()?;
            let of = if slice { match self.tt.get(t) { Some(d) if matches!(d.kind, Kind::Vec | Kind::Array | Kind::Slice) => self.tt.def(Kind::Slice, d.elem, 0), _ => STR } } else { t };
            // Those of `impl B<f64>` are only for that one.
            if std { if self.tt.unify(this, of) { return Some((sym, env)) } } else if self.tt.fits_type(this, of) { return Some((sym, env)) }
        }
        None
    }
    /// Is it a list of `Cow<str>`, `Box<str>` or `Rc<str>`? What the compiler has itself is for `String` and `&str`.
    fn has_texts(&self, t: Tv) -> bool {
        let Some(e) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Vec | Kind::Array | Kind::Slice)).map(|d| self.res(d.elem)) else { return false };
        if let Some((of, to)) = self.tt.owner(e) { return to == STR && self.sigs.name(of) != "Weak" }
        self.tt.as_struct(e).is_some_and(|s| is_std(s.sym) && self.sigs.name(s.sym) == "Cow" && self.res(s.args[0]) == STR)
    }
    /// The type for which an `impl` block has this, if `t` is not one: `B<f64>`.
    pub(super) fn only_for(&mut self, t: Tv, name: &[u8]) -> Option<String> {
        let (sym, sig) = self.member(t, name)?;
        let a = crate::block_of(sig)?;
        if self.own_function(t, name).is_some() { return None }
        let mut all = String::new();
        for a in std::iter::once(a).chain(self.sigs.twins(self.sigs.name(sym)).into_iter().map(|t| t.1)) {
            let mut m = String::new();
            a.this.write_named(&mut m, &a.gen_.types);
            if !all.is_empty() { all += "` and `" }
            all += &crate::names::shown(&m);
        }
        Some(all)
    }
    /// Search the receiver first, then the slice or str it dereferences to.
    /// Only a displayed library error needs an owned name.
    pub(super) fn kind_names(&self, t: Tv) -> impl Iterator<Item = ReceiverName<'s>> + use<'s> {
        let std = |name: &'static str| Some(ReceiverName { name, std: true, part: false });
        let part = |name: &'static str| Some(ReceiverName { name, std: true, part: true });
        let names = if let Some(s) = self.tt.as_struct(t) {
            [s.closure.is_none().then(|| ReceiverName { name: self.sigs.name(s.sym), std: is_std(s.sym), part: false }), None]
        } else if t < PRIMS {
            [std(crate::item::prim_name(t)), None]
        } else {
            match self.tt.kind(t) {
                Some(Kind::Vec) => [std("Vec"), part("[]")],
                Some(Kind::Array) => [std("[;]"), part("[]")],
                Some(Kind::Slice) => [std("[]"), None],
                Some(Kind::String) => [std("String"), part("str")],
                Some(Kind::Str | Kind::RefStr) => [part("str"), None],
                Some(Kind::Option) => [std("Option"), None],
                Some(Kind::Result) => [std("Result"), None],
                // Only the parse errors have a library name. Formatting a
                // reference or tuple here walks all its component types.
                Some(Kind::Fault) => [FAULTS[(t - FAULT) as usize].rsplit("::").next().and_then(std), None],
                Some(Kind::Ref | Kind::RefMut | Kind::Tuple) | None => [None, None],
            }
        };
        names.into_iter().flatten()
    }
    fn trait_method(&self, of: SymId, name: &[u8]) -> Option<(SymId, &'s FnSig)> {
        let full = [self.sigs.name(of), "::", std::str::from_utf8(name).ok()?].concat();
        let method = if is_std(of) { instance::std_item(&full) } else { self.sigs.look(&full, false) };
        match method { Some((sym, Sig::Fn(f))) => Some((sym, f)), _ => None }
    }
    /// The path of a `use` that may begin with what another one of the file brings: `use std::fmt; use fmt::Write;`.
    fn whole_path<'n>(&self, path: &'n str) -> std::borrow::Cow<'n, str> {
        if path.starts_with("std::") || !path.contains("::") { return path.into() }
        self.sigs.real(path, |used| self.tt.used_indirectly(used))
    }
    /// Can the functions of a trait be called as methods at `at`? Those that not every file sees must be
    /// brought in by `use`, of the file or of a block around that place.
    /// Stands this trait of the library for methods that a slice has itself in Rust?
    fn is_part_off(&self, of: SymId) -> bool { is_std(of) && matches!(self.sigs.name(of), "PartOff" | "PartOffMut") }
    fn in_scope(&self, of: SymId, at: u32) -> bool { self.surely(of, at).is_some() }
    /// The same, and whether that is sure: if several `*` bring a trait of this name, rustc takes one of them and warns.
    fn surely(&self, of: SymId, at: u32) -> Option<bool> {
        if self.tt.frame.std { return is_std(of).then_some(true) }
        let home = self.home(at);
        if !is_std(of) && home.is_none() { return Some(true) }
        let name = self.sigs.name(of);
        let is = |path: &str| if is_std(of) { crate::names::find(&self.whole_path(path)) == Some(name) } else { *path == *name };
        // In its own `impl`, a trait is always there, also in what stands in a function of that, unless it is in another `impl`.
        let owners = self.p.scope.owner.into_iter().chain(home.iter().flat_map(|(m, home)| m.functions(*home)).map(crate::owner));
        if let Some(o) = owners.filter(|o| !o.is_empty() && self.tt.look_trait(o, false).is_none()).next().filter(|o| o.starts_with('<'))
            && let Some(i) = self.sigs.find(o.as_bytes(), crate::lex::hash(o.as_bytes())) && let Some(i) = self.tt.impl_sig(i) && self.tt.look_trait(&i.of.name, false) == Some(of) { return Some(true) }
        if is_std(of) && (crate::names::is_prelude(name) || self.is_part_off(of)) { return Some(true) }
        if let Some((m, home)) = home { return if m.brings(home, is) { Some(true) } else { m.may_bring(home, is).then_some(false) } }
        if self.tt.uses_of(is) { return Some(true) }
        let mut found = None;
        for u in self.p.uses.iter().filter(|u| (u.from..u.to).contains(&at) && is(&u.is.path)) {
            let star = |u: &Used| self.p.src(u.is.at.0, u.is.at.0 + 1) == b"*";
            if !star(u) { return Some(true) }
            // What the same block writes out hides what a `*` brings there.
            let mut same = self.p.uses.iter().filter(|o| o.from == u.from && o.is.name == u.is.name && o.spaces[Space::Type as usize]);
            if same.clone().any(|o| !star(o)) { continue }
            if same.all(|o| is(&o.is.path)) { return Some(true) }
            found = Some(false);
        }
        found
    }
    /// A method of the trait `of` was found for `t`.
    fn must_be_sure(&mut self, of: SymId, t: Tv, name: &[u8], at: (u32, u32)) {
        if self.tt.modules().is_none() && self.p.uses.is_empty() || self.is_given(of, t) || self.surely(of, at.0) != Some(false) { return }
        let m = format!("`{}` is a function of the trait `{1}`, and more than one `*` brings a trait of this name; rustc takes one of them with a warning, Pon wants a `use` that writes out which one is meant", String::from_utf8_lossy(name), self.sigs.name(of));
        self.report("ambiguous", at, m, None);
    }
    /// Is `t` a type parameter of which a bound says that it has this trait? Then the trait need not be in scope.
    fn is_given(&self, of: SymId, t: Tv) -> bool { is_param(t) && self.tt.param(t).of.is_none() && self.tt.givens.iter().any(|g| g.of == of && self.tt.find(g.args[0]) == t) }
    /// The traits that have a function of this name: the trait and the function. `given`: also those that are only
    /// there for some type parameter.
    pub(super) fn traits_with(&self, name: &[u8], given: bool, at: u32) -> Vec<(SymId, SymId, &'s FnSig)> {
        let name = std::str::from_utf8(name).unwrap_or("");
        if matches!(name, "write" | "write_all" | "write_fmt" | "flush") && !self.tt.frame.std
            && (self.home(at).is_some_and(|(m, home)| m.brings(home, |p| p == "std::io::Write")) || self.tt.uses_of(|p| self.whole_path(p) == "std::io::Write") || self.p.uses.iter().any(|u| self.whole_path(&u.is.path) == "std::io::Write")) { instance::std_item("IoWrite"); }
        self.sigs.traits_with(name, self.tt.tests).filter(|t| given && self.tt.givens.iter().any(|g| g.of == *t) || self.in_scope(*t, at)).filter_map(|t| self.trait_method(t, name.as_bytes()).map(|(s, f)| (t, s, f))).collect()
    }

    /// The function a call names, and None after reporting that there is none.
    pub(super) fn named_callee(&mut self, name: [u32; NAME], typed: [u32; 2]) -> Option<Callee<'s>> {
        if name[1] != 0 || (self.sigs.has_uses() || !self.p.uses.is_empty()) && !self.real(name).0.is_empty() { return self.path_call(name, typed) }
        let (sym, f) = self.called(name)?;
        Some(self.fresh(sym, f, vec![], typed, (name[2], name[3])))
    }

    // -------------------------------------------- Lifetimes that are written

    /// Does the written type number `i` name lifetimes?
    pub(super) fn says(&self, i: u32) -> bool { self.plan.is_none() && self.tt.says(&self.p.types[i as usize].0) }
    /// The same for what a function is called for: what it demands may be demanded of a type parameter here.
    fn says_for(&self, i: u32) -> bool { self.says(i) || self.is_template && self.plan.is_none() && self.p.types[i as usize].0.names_param() }
    pub(super) fn said_type(&mut self, t: Type, at: (u32, u32)) -> Option<u32> {
        if self.plan.is_some() || !self.tt.says(&t) { return None }
        self.p.types.push((t, at));
        Some(self.p.types.len() as u32 - 1)
    }
    /// The type `t` that stands before the last `::` of a name, or is it all if it is `alone`, if that names lifetimes.
    pub(super) fn named_type(&mut self, name: [u32; NAME], alone: bool, t: Tv) -> Option<u32> {
        if t < STRUCT || self.plan.is_some() || !self.tt.holds(&self.tt.vars, t) { return None }
        if alone && let Some(t) = self.own_item(name) { return self.said_type(t, (self.before(name).0, name[3])) }
        if name[1] == IN_TYPES { return self.says(name[0]).then_some(name[0]) }
        let (q, short) = self.real(name);
        let of = match (alone, q.is_empty()) { (false, _) => q, (true, true) => short, _ => [&*q, b"::", &*short].concat().into() };
        let at = (if name[1] == 0 || name[1] == IN_TYPES { name[2] } else { name[0] }, name[3]);
        if &*of == b"Self" { let this = self.p.scope.this.clone()?; return self.said_type(this, at) }
        let of = String::from_utf8_lossy(&of);
        let (_, Sig::Alias(a)) = self.tt.look(&of)? else { return None };
        if a.generics.as_ref().is_some_and(|g| !g.types.is_empty()) && self.tt.says(&Type::Named((&*of).into())) { self.report("unsupported", at, format!("`{of}` names a lifetime, so write its type arguments too"), None); return None }
        self.said_type(Type::Named(of.into()), at)
    }
    /// The node, or the pattern, has this type.
    pub(super) fn say_type(&mut self, node: u32, name: [u32; NAME], alone: bool, t: Tv) { if let Some(i) = self.named_type(name, alone, t) { self.say(node, vec![(says::WHOLE, i)]) } }
    pub(super) fn say(&mut self, node: u32, says: Vec<(u32, u32)>) {
        if says.is_empty() || self.plan.is_some() { return }
        self.c.says.extend(says.into_iter().map(|(part, i)| (node, part, i)));
        (self.c.keeps, self.c.needs_flow) = (true, true);
    }

    // -------------------------------------------- Arguments

    /// Check the arguments of a call and give the type of its result. `skip`: the receiver of a
    /// method, which is checked already.
    pub(super) fn pass(&mut self, id: u32, n: Node, c: &Callee<'s>, skip: usize, name: [u32; NAME], exp: Exp) -> Tv {
        // Eight scalar arguments plus a hidden result pointer exceed the ABI.
        // Group the segments in source order before checking their element types.
        let mut n = n;
        if crate::instance::is_net(c.sym) && self.sigs.name(c.sym) == "Ipv6Addr::new" {
            if n.c != 8 || skip != 0 {
                self.report("bad-call", (n.start, n.end), "Ipv6Addr::new takes eight segments".into(), None);
                return ERR;
            }
            let array = self.p.nodes.len() as u32;
            self.p.nodes.push(Node { kind: K::Array, op: 0, flags: n.flags & CF, a: n.b, b: n.c, c: NONE, ..n });
            self.c.tys.push(ERR);
            n.b = self.p.extra.len() as u32;
            n.c = 1;
            self.p.extra.push(array);
            self.p.nodes[id as usize] = n;
        }
        if c.f.body.is_none() { self.say(id, c.says.clone()); return self.arguments(n, c.f, skip, name) }
        let at = (name[2], name[3]);
        if self.sigs.is_testing(c.sym) { self.tt.used(c.sym) }
        let (params, ret) = self.signature(c, at);
        self.pointers = is_std(c.sym) && self.sigs.name(c.sym) == "ptr_eq";
        self.pass_types(id, n, (&params[skip.min(params.len())..], ret), at, exp);
        // rustc lints method syntax and the two free fences, but not UFCS.
        if n.c == 1 {
            self.check_order(c.sym, n);
        }
        self.c.calls.push(Called { node: id, key: self.key_of(id), sym: c.sym, env: c.env.clone(), stars: 0, borrow: None });
        if crate::lower::guarded_std_int(self.sigs, c.sym).is_some() { self.heavy = true; }
        self.say(id, c.says.clone());
        ret
    }
    /// Whether a call is `mem::discriminant` of what is no enum, which a lint of rustc refuses. It is asked when all types
    /// are known: `let x = Default::default()` may become a number long after the call.
    pub(super) fn check_called(&mut self, call: usize) {
        let c = &self.c.calls[call];
        if !is_std(c.sym) { return }
        match self.sigs.name(c.sym) {
            "discriminant" => {}
            // rustc looks at these numbers while it compiles the call.
            "[]::as_chunks" | "[]::as_chunks_mut" | "[]::as_rchunks" | "[]::as_rchunks_mut" | "[]::array_windows" => {
                if c.env.last().and_then(|n| self.tt.number_of(self.res(*n))) == Some(0) {
                    self.report("bad-call", self.span(c.node), "the number of elements of the arrays must not be 0".into(), None);
                }
                return;
            }
            _ => return,
        }
        let (n, Some(&t)) = (self.node(c.node), c.env.first()) else { return };
        let t = self.res(t);
        if n.kind != K::Call || t == ERR || self.tt.any(&self.tt.vars, t, &is_param) || matches!(self.tt.kind(t), Some(Kind::Option | Kind::Result)) || self.tt.as_struct(t).is_some_and(|s| s.variants.is_some()) { return }
        let m = format!("the return value of `mem::discriminant` is unspecified when called with a non-enum type `{}`", self.show(t));
        self.report("bad-call", (n.start, n.end), m, None);
    }
    /// Like invalid_atomic_ordering, check a written variant. A variable,
    /// even one whose value is obvious, is checked by the library instead.
    fn check_order(&mut self, sym: SymId, n: Node) {
        if !is_std(sym) || n.c == 0 { return }
        let name = self.sigs.name(sym);
        if !matches!(name.as_bytes().first(), Some(b'A' | b'f' | b'c')) { return }
        let method = match name.split_once("::") {
            Some((owner, method)) if instance::is_atomic(owner) => method,
            None if matches!(name, "fence" | "compiler_fence") => name,
            _ => return,
        };
        let update = matches!(method, "fetch_update" | "try_update" | "update");
        if n.c <= update as u32 { return }
        let id = self.p.extra[(n.b + n.c - 1 - update as u32) as usize];
        let order = self.node(id);
        if order.kind != K::Variant { return }
        let why = match (method, order.c) {
            ("load", 1 | 3) => "atomic loads cannot have `Release` or `AcqRel` ordering",
            ("store", 2 | 3) => "atomic stores cannot have `Acquire` or `AcqRel` ordering",
            ("fence" | "compiler_fence", 0) => "memory fences cannot have `Relaxed` ordering",
            (_, 1 | 3) if update || matches!(method, "compare_exchange" | "compare_exchange_weak") => "failure ordering cannot be `Release` or `AcqRel`",
            _ => return,
        };
        self.report("invalid-atomic-ordering", self.span(id), why.into(), None);
    }
    /// The same for these types of parameters and result.
    pub(super) fn pass_types(&mut self, id: u32, n: Node, (params, ret): (&[Tv], Tv), at: (u32, u32), exp: Exp) {
        let pointers = std::mem::take(&mut self.pointers);
        let right_count = params.len() == n.c as usize;
        if !right_count {
            let s = if params.len() == 1 { "" } else { "s" };
            let msg = format!("`{}` takes {} argument{s}, but {} were given", self.text(at), params.len(), n.c);
            self.report("wrong-argument-count", (n.start, n.end), msg, None);
        }
        // What the context wants says something of the arguments.
        // The second is the same with what is still open in it.
        let (hints, loose): (Vec<Option<Tv>>, Vec<Option<Tv>>) = match exp {
            Exp::Has(w) if right_count && self.is_open(ret) && !self.is_unknown(self.res(w)) => {
                // Its parts must be there before the trial, as those are that it leads to.
                let w = self.tt.frozen(w).unwrap_or(w);
                let (made, count, vars) = (self.tt.made(), self.tt.params.len(), self.tt.vars.0.len());
                self.tt.attempt(|tt| {
                    if !tt.unify(ret, w) { return Default::default() }
                    // What is new goes away again.
                    params.iter().map(|p| {
                        let known = tt.frozen(*p).filter(|t| tt.is_older(*t, made, count));
                        let open = if known.is_some() { None } else { tt.rebuilt(*p, true).filter(|t| tt.is_older(*t, made, count) && !tt.any(&tt.vars, *t, &|t| is_var(t) && (t - VAR) as usize >= vars)) };
                        (known, open)
                    }).unzip()
                })
            }
            _ => Default::default(),
        };
        // Closures come last, because the others say what they are given.
        // Checking can rewrite nodes. Remember the original positions only
        // when some arguments need a second pass.
        let closure = |i: u32| self.node(self.p.extra[(n.b + i) as usize]).kind == K::Closure;
        let closures_at: Vec<bool> = if (0..n.c).any(closure) { (0..n.c).map(closure).collect() } else { vec![] };
        for closures in [false, true] {
            if closures && closures_at.is_empty() { break }
            for i in 0..n.c as usize {
                let a = self.p.extra[n.b as usize + i];
                if !closures_at.is_empty() && closures_at[i] != closures { continue }
                let want = if right_count { params[i] } else { ERR };
                if closures { self.select() }
                let mut r = self.res(want);
                // A reference becomes what the context wants before anything else is known of it.
                if self.is_unknown(r) && let Some(h) = hints.get(i).copied().flatten().map(|h| self.res(h)) && self.is_reference(h) && !self.pointee(h).is_some_and(|p| self.tt.object_in(p.1).is_some()) && self.unify(want, h) { r = h }
                if self.is_reference(r) || want == ERR {
                    if pointers && want != ERR {
                        // ptr::eq accepts either mutability but does not dereference
                        // a smart pointer or borrow the elements of a vector.
                        self.brief = a;
                        self.c.needs_flow = true;
                        let t = self.any(a, Exp::Has(r));
                        let t = self.res(t);
                        if let Some((have, _)) = self.tt.raw_pointer(t) && self.unify(have, self.behind(r)) {
                            // Compare the addresses directly. A null operand
                            // cannot be converted into a reference.
                            self.p.nodes[id as usize] = Node { kind: K::Raw, op: special::PTR_EQ, ..n };
                            self.heavy = true;
                        } else if let (Some((_, have)), Some((_, to))) = (self.pointee(t), self.pointee(r)) && self.unify(have, to) {
                            self.refer(a, t, r, true);
                        } else if t != ERR && t != NEVER { self.mismatch(a, t, r, false) }
                    } else { self.argument(a, r) }
                    let m = self.node(a);
                    if m.kind == K::Ref && !self.tt.is_unsized(self.behind(r)) { self.fix_address(m.a) }
                } else {
                    let hint = hints.get(i).copied().flatten().map(|h| self.res(h));
                    let object = hint.filter(|h| self.tt.object_in(*h).is_some());
                    let t = self.expr(a, match hint.map(|h| (h, self.tt.get(h))) {
                        Some((_, Some(d))) if d.kind == Kind::Slice => Exp::Elem(d.elem),
                        _ => object.map_or(Exp::Has(hint.unwrap_or(want)), |o| self.about(a, o)),
                    });
                    // Where a `dyn` is wanted, it becomes one before anything else is known of it.
                    let of = |c: &Self, t: Tv| c.tt.owner(t).map(|o| o.1).or(c.pointee(t).map(|p| p.1));
                    let list = self.tt.owner(self.res(t)).is_some_and(|x| self.tt.kind(x.1) == Some(Kind::Array));
                    // So does a closure or a function where a pointer to one is wanted, as in `LazyCell::new(|| 3)`.
                    let points = |c: &Self, h: Tv| c.tt.is_pointer(h) && c.is_open_var(c.res(want)) && c.tt.called_as(c.res(t)).is_some();
                    let goal = hint.filter(|h| points(self, *h) || of(self, *h).is_some_and(|o| self.tt.object_in(o).is_some() || list && self.tt.kind(o) == Some(Kind::Slice)));
                    // A `&mut` becomes a raw pointer before anything else is known of it.
                    let goal = goal.or_else(|| {
                        let (h, t) = (hint?, self.res(t));
                        let (elem, mutable) = self.tt.raw_pointer(h)?;
                        (self.is_unknown(self.res(want)) && self.tt.is_ref(t) && (!mutable || self.tt.kind(t) == Some(Kind::RefMut)) && self.tt.fits_type(self.behind(t), elem)).then_some(h)
                    });
                    // And what leaves something open gets it from there, as in `fold(Default::default(), |all, x| ..)`.
                    let goal = goal.or_else(|| hint.or_else(|| loose.get(i).copied().flatten().map(|h| self.res(h))).filter(|h| self.gets_from(t, *h)));
                    self.coerce(a, t, goal.unwrap_or(want));
                    if let Some(g) = goal { self.unify(want, g); }
                    let m = self.node(a);
                    if m.kind == K::Ref { self.fix_address(m.a) }
                }
            }
        }
        self.select();
        self.c.needs_flow = true;
        self.gives(id, ret);
    }

    // -------------------------------------------- Methods

    /// Is something in `t` not known that `hint` may say? A `dyn` is no part of what is made for it, which turns into that later.
    #[cold]
    #[inline(never)]
    fn gets_from(&mut self, t: Tv, hint: Tv) -> bool {
        self.is_open(t) && !self.is_unknown(hint) && !self.tt.any(&self.tt.vars, hint, &|t| self.tt.is_object(t)) && self.tt.attempt(|tt| tt.unify(t, hint))
    }

    /// Are the methods of a receiver of type `t` those of a parameter, or could they be of a trait or
    /// of a type with arguments? The others are found faster.
    pub(super) fn is_generic(&self, id: u32, t: Tv, name: &[u8]) -> bool {
        if self.plan.is_some() && self.planned(id).is_some() { return true }
        debug_assert!(!self.tt.frame.std || crate::instance::library_calls(std::str::from_utf8(name).unwrap()));
        // A primitive has no user-defined inherent methods or type arguments.
        // Library preparation must record the question even with no program
        // traits. In ordinary code avoid converting the name in that case.
        if t < PRIMS {
            return (self.sigs.has_impls() || self.tt.frame.std)
                && self.sigs.own_traits_with(std::str::from_utf8(name).unwrap_or(""), self.tt.tests)
        }
        let mut t = t;
        while let Some((_, to)) = self.pointee(t) { t = to }
        if is_param(t) || self.tt.as_struct(t).is_some_and(|s| s.closure.is_some() || !s.args.is_empty() || is_std(s.sym)) { return true }
        // A derived or library method taking &self can precede an inherent
        // &mut self method even when the program declares no traits or impls.
        // Library preparation must record the question about own traits in any case.
        let word = std::str::from_utf8(name).unwrap_or("");
        (self.sigs.has_impls() || self.tt.frame.std) && self.sigs.own_traits_with(word, self.tt.tests)
            || self.member(t, name).is_some() && self.sigs.traits_with(word, self.tt.tests).next().is_some()
    }

    fn builtin_receiver(&self, t: Tv, name: &[u8], borrow: Option<Kind>) -> bool {
        let (kind, t) = match (borrow, self.pointee(t)) {
            (None, Some((k, to))) => (Some(k), to),
            _ => (borrow, t),
        };
        let Some(op) = builtin::find(name, self.groups(t)) else { return false };
        if op == builtin::INT_ABS && is_unsigned(t) || !self.is_own_op(t, op) { return false }
        match builtin::METHODS[op as usize].takes {
            builtin::Takes::Value => kind.is_none(),
            builtin::Takes::Look => kind == Some(Kind::Ref),
            builtin::Takes::Change | builtin::Takes::ChangeSlice => kind == Some(Kind::RefMut),
        }
    }
    /// Is this built-in method of a type one of a trait in Rust?
    fn of_trait(&self, t: Tv, name: &[u8]) -> bool { std::str::from_utf8(name).is_ok_and(of_a_trait) && !(is_float_ty(t) && matches!(name, b"max" | b"min" | b"clamp")) }
    /// Has the type a method of this name from a trait of the standard library, which is not in Pon, for this receiver?
    fn shares(&mut self, t: Tv, name: &[u8], borrow: Option<Kind>) -> bool {
        let to = match (borrow, self.pointee(t)) { (None, Some((_, to))) => to, _ => t };
        self.of_trait(to, name) && self.builtin_receiver(t, name, borrow) && self.has_trait_with(to, name)
    }
    /// Has the type itself a method of this name that the compiler knows how to do?
    pub(super) fn applies(&mut self, t: Tv, name: &[u8]) -> bool {
        if self.tt.as_struct(t).is_none_or(|s| is_std(s.sym)) { return builtin::find(name, self.groups(t)).is_some() || t >= STRUCT && self.lacks(t, name, false) }
        self.of_trait(t, name) && self.has_trait_with(t, name)
    }
    /// Has a type the trait of the standard library that this method is of?
    fn has_trait_with(&mut self, to: Tv, name: &[u8]) -> bool {
        let known = match name {
            b"clone" => Known::Clone,
            b"eq" | b"ne" => Known::PartialEq,
            b"to_string" => Known::Display,
            b"to_owned" => { if self.tt.is_unsized(to) { return true } Known::Clone }
            b"cmp" | b"max" | b"min" | b"clamp" => Known::Ord,
            _ => Known::PartialOrd,
        };
        let args = vec![to; 1 + matches!(known, Known::PartialEq | Known::PartialOrd) as usize];
        !matches!(self.tt.attempt(|tt| tt.ask(&Trait { of: crate::instance::known_sym(known as usize), args }, 0)), Answer::No)
    }
    /// Has the list or text itself this, and not only the slice or `str` in it?
    fn is_own_op(&self, t: Tv, op: u8) -> bool {
        let m = &builtin::METHODS[op as usize];
        let own = match self.tt.kind(t) { Some(Kind::String) => builtin::STRING, Some(Kind::Vec) => builtin::VEC, Some(Kind::Array) => 0, _ => return true };
        m.on & own != 0 || matches!(op, builtin::LEN | builtin::IS_EMPTY | builtin::AS_BYTES) && own != 0 || of_a_trait(m.name)
    }
    /// Is this function not one of the list or text itself, but of the slice or `str` in it?
    fn of_part(&self, t: Tv, f: SymId) -> bool {
        let part = match self.tt.kind(t) { Some(Kind::Vec | Kind::Array) => "[]::", Some(Kind::String) => "str::", _ => return false };
        self.sigs.name(f).trim_start_matches(':').starts_with(part)
    }
    /// Has the type itself a method of this name in Rust, which Pon does not have? It would go before that of a trait.
    fn lacks(&self, t: Tv, name: &[u8], by_path: bool) -> bool {
        if self.tt.frame.std { return false }
        // The traits that stand for these are looked at where Rust looks at the methods.
        if is_part_off_name(name) && !matches!(self.tt.kind(t), Some(Kind::Vec)) { return false }
        let Ok(name) = std::str::from_utf8(name) else { return false };
        let has = |of: &str| crate::rust_names::method(of, name);
        [Some(t), self.pointee(t).map(|p| p.1)].into_iter().flatten().any(|t| {
            let is = match self.tt.kind(t) {
                Some(Kind::Vec) => has("Vec") && (!has("[]") || matches!(name, "as_ptr" | "as_mut_ptr")),
                Some(Kind::String) => has("String") && !has("str"),
                // What a `Box` has is called by path.
                _ => self.kind_names(t).next().is_some_and(|n| n.std && (by_path || n.name != "Box") && has(n.name)),
            };
            is && !self.kind_names(t).any(|n| !n.part && instance::std_item(&[n.name, "::", name].concat()).is_some())
                && builtin::find(name.as_bytes(), self.groups(t)).is_none_or(|op| !self.is_own_op(t, op) || op == builtin::INT_ABS && is_unsigned(t))
        })
    }
    #[cold]
    fn lacking(&mut self, t: Tv, name: &[u8], of: SymId, at: (u32, u32)) {
        let m = format!("in Rust, `{}` has a method `{1}` of its own, which may go before the one of `{2}`, but Pon does not have it; write `{2}::{1}(..)`", self.show(t), String::from_utf8_lossy(name), self.sigs.name(of));
        self.report("unsupported", at, m, None);
    }

    /// The method `name` that generic code or a trait gives for a receiver of type `t`, as rustc
    /// looks for it. `own`: only those of types themselves and of traits of the file.
    fn probe(&mut self, t: Tv, name: &[u8], at: (u32, u32)) -> Option<Pick<'s>> {
        let traits = self.traits_with(name, true, at.0);
        let (mut u, mut stars, mut unbox) = (self.res(t), 0, false);
        let ours = traits.iter().any(|t| !is_std(t.0));
        // What the slice or `str` in a list or text has comes after what that itself has.
        let mut later = None;
        loop {
            if self.is_unknown(u) { return None }
            let again = later.is_some();
            let mut own = later.take().or_else(|| self.own_or_led(u, name, true).and_then(|(sym, env)| match self.sigs.signature(sym) { Some(Sig::Fn(f)) if f.has_self && !f.typed => Some((sym, f, env)), _ => None }));
            let part = match self.tt.get(u) { Some(d) if matches!(d.kind, Kind::Vec | Kind::Array) => self.tt.def(Kind::Slice, d.elem, 0), Some(d) if d.kind == Kind::String => STR, _ => NONE };
            if !again && own.as_ref().is_some_and(|o| part != NONE && self.of_part(u, o.0) || is_std(o.0) && !self.tt.frame.std && self.tt.boxed(u).is_none() && !self.tt.is_object(u) && self.seen(o.0) == Seen::No) { later = own.take() }
            // After dereferencing, let method() distinguish the built-in from
            // its library overload (e.g. an index versus a named range).
            if unbox && own.is_some() && builtin::find(name, self.groups(u)).is_some() { return None }
            let form = |f: &FnSig| match f.params[0] { Type::Ref(..) => Some(Kind::Ref), Type::RefMut(..) => Some(Kind::RefMut), _ => None };
            for borrow in [None, Some(Kind::Ref), Some(Kind::RefMut)] {
                if ours && name == b"as_mut" && (borrow == Some(Kind::RefMut) && matches!(self.tt.kind(u), Some(Kind::String | Kind::Str)) || borrow.is_none() && self.pointee(u).is_some_and(|p| p.0 == Kind::RefMut && matches!(self.tt.kind(p.1), Some(Kind::String | Kind::Str)))) {
                    self.report("unsupported", at, NO_STR.into(), None);
                    return None;
                }
                let mut lent = None;
                // Only one of the three receiver forms can match.
                if let Some((sym, f, env)) = &mut own && form(f) == borrow {
                    let pick = Pick { callee: Callee { sym: *sym, f, env: std::mem::take(env), says: vec![] }, stars, borrow };
                    if !(ours && self.seen(*sym) == Seen::ByTrait) { return Some(pick) }
                    lent = Some(pick);
                }
                // A built-in one of the type itself goes before those of traits.
                // But one that is of a trait in Rust is there together with them, if the type has that.
                let shared = ours && self.shares(u, name, borrow);
                if ours && !shared && self.builtin_receiver(u, name, borrow) && !self.of_trait(u, name) {
                    // The library may have another form of it, as for `v.get(r)`; `found_method` knows which one is meant.
                    let (of, kind) = if borrow.is_some() { (u, borrow) } else { self.pointee(u).map_or((u, None), |p| (p.1, Some(p.0))) };
                    let (sym, env) = self.own_or_led(of, name, true).filter(|o| is_std(o.0))?;
                    let f = self.sigs.function(sym).filter(|f| f.has_self && !f.typed && form(f) == kind)?;
                    return Some(Pick { callee: Callee { sym, f, env, says: vec![] }, stars, borrow });
                }
                // One of a `T` that takes a `&T` is also there for the `&T`.
                if borrow.is_none() && !traits.is_empty() && let Some((kind, to)) = self.pointee(u)
                    && let Some((sym, env)) = self.own_function(to, name)
                    && let Some(f) = self.sigs.function(sym)
                    && f.has_self && !f.typed && form(f) == Some(kind) && !self.of_part(to, sym)
                {
                    let pick = Pick { callee: Callee { sym, f, env, says: vec![] }, stars, borrow: None };
                    if !(ours && self.seen(sym) == Seen::ByTrait) { return Some(pick) }
                    lent = Some(pick);
                }
                let mut found: Option<(Pick<'s>, SymId)> = None;
                for &(trait_, sym, f) in &traits {
                    if !f.has_self || f.typed { continue }
                    if borrow.is_none() && form(f).is_none() && self.tt.is_unsized(u) {
                        // Rust takes this one, and then it has no size.
                        if u < STRUCT || !self.tt.is_object(u) {
                            let args = std::iter::once(u).chain((1..self.tt.trait_sig(trait_)?.around.gen_.types.len()).map(|_| self.tt.new_var())).collect();
                            if self.in_scope(trait_, at.0) && matches!(self.tt.attempt(|tt| tt.ask(&Trait { of: trait_, args }, 0)), Answer::Yes(_)) {
                                let m = format!("`{}` takes the value itself, but a `{}` has no fixed size; borrow it with `&`, in parentheses", String::from_utf8_lossy(name), self.show(u));
                                self.report("unsized-value", at, m, None);
                                return None;
                            }
                        }
                        continue;
                    }
                    // What `Self` is if the method takes a `u`, borrowed like this.
                    let this = match form(f) {
                        k if k == borrow => u,
                        None => match borrow { Some(k) => self.tt.def(k, u, 0), None => u },
                        Some(k) if borrow.is_none() && self.pointee(u).is_some_and(|p| p.0 == k) => self.pointee(u).map_or(ERR, |p| p.1),
                        _ => continue,
                    };
                    if !self.is_given(trait_, this) && !self.in_scope(trait_, at.0) { continue }
                    let count = self.tt.trait_sig(trait_)?.around.gen_.types.len();
                    let args: Vec<Tv> = std::iter::once(this).chain((1..count).map(|_| self.tt.new_var())).collect();
                    let is = Trait { of: trait_, args };
                    match self.tt.attempt(|tt| tt.ask(&is, 0)) {
                        Answer::No => continue,
                        // With an unknown right hand side, PartialEq for a
                        // reference waits. It cannot hide an inherent eq/ne
                        // if the type behind it has no comparison at all.
                        Answer::Wait if instance::known(trait_) == Some(Known::PartialEq)
                            && let Some((_, to)) = self.pointee(this)
                            && self.member(to, name).is_some()
                            && !self.tt.reference_can_compare(&is, to) => continue,
                        _ => {}
                    }
                    let args = is.args;
                    // What a bound says of a parameter goes first.
                    let given = self.is_given(trait_, this);
                    // That of the slice itself goes before those of traits.
                    if let Some((_, other)) = &found {
                        if self.is_part_off(*other) { break }
                        if self.is_part_off(trait_) { found = None }
                    }
                    if let Some((_, other)) = &found && self.is_given(*other, this) == given {
                        self.ambiguous(name, *other, trait_, at);
                        break;
                    }
                    if found.is_none() || given { found = Some((Pick { callee: Callee { sym, f, env: args, says: vec![] }, stars, borrow }, trait_)) }
                }
                if let Some(pick) = lent {
                    let Some((_, of)) = found.filter(|f| !is_std(f.1)) else { return Some(pick) };
                    self.both(name, of, at);
                    return None;
                }
                if shared {
                    if let Some((_, of)) = found && !is_std(of) { self.both(name, of, at) }
                    return None;
                }
                if let Some((pick, of)) = found {
                    if own.is_none() && !(is_std(of) && self.tt.as_struct(u).is_some() || self.is_part_off(of)) && self.lacks(u, name, false) { self.lacking(u, name, of, at); return None }
                    self.must_be_sure(of, pick.callee.env.first().copied().unwrap_or(u), name, at);
                    return Some(pick);
                }
            }
            if part != NONE { u = part; continue }
            if later.is_some() { continue }
            match self.pointee(u) {
                Some((_, to)) => (u, stars) = (to, stars + 1),
                None if self.tt.may_lead_on(u) && self.applies(u, name) => return None,
                None => match self.led_to(u) { Some(to) => (u, stars, unbox) = (self.res(to), stars + 1, true), None => break },
            }
        }
        None
    }

    /// Call a method with a `self` like `Rc<Self>`, if there is one for a receiver of type `t`.
    pub(super) fn typed_method(&mut self, id: u32, n: Node, t: Tv, exp: Exp) -> Option<Tv> {
        // Then the plan has it.
        if self.plan.is_some() { return None }
        let name = self.name_before(n.b);
        let at = (name[2], name[3]);
        let short = self.p.src(at.0, at.1);
        let mut steps = vec![self.res(t)];
        while let u = steps[steps.len() - 1] && let Some(to) = self.pointee(u).map(|p| p.1).or_else(|| self.led_to(u)) { steps.push(self.res(to)) }
        // All that has this name, of the types themselves and of traits.
        let (mut all, mut others) = (vec![], false);
        for &u in &steps {
            if self.is_unknown(u) { return None }
            let Some((sym, env)) = self.own_function(u, short) else { continue };
            if let Some(f) = self.sigs.function(sym).filter(|f| f.has_self) { if f.typed { all.push((sym, f, env, None)) } else { others = true } }
        }
        for (of, sym, f) in self.traits_with(short, true, at.0) {
            if !f.has_self || all.iter().any(|a| a.0 == sym) { continue }
            let env: Vec<Tv> = (0..self.tt.trait_sig(of)?.around.gen_.types.len()).map(|_| self.tt.new_var()).collect();
            if f.typed { all.push((sym, f, env, Some(of))); continue }
            others |= steps.iter().any(|u| { let args = [&[*u], &env[1..]].concat(); !matches!(self.tt.attempt(|tt| tt.ask(&Trait { of, args }, 0)), Answer::No) });
        }
        if all.is_empty() { return None }
        for (stars, &u) in steps.iter().enumerate() {
            for borrow in [None, Some(Kind::Ref), Some(Kind::RefMut)] {
                let have = borrow.map_or(u, |k| self.tt.def(k, u, 0));
                let mut found: Option<(usize, Tv)> = None;
                for (i, (sym, f, env, of)) in all.iter().enumerate() {
                    let Ok(want) = self.tt.inside(*sym, env.clone(), |tt| tt.resolve_unsized(&f.params[0])) else { continue };
                    if !self.tt.attempt(|tt| tt.unify(want, have) && of.is_none_or(|of| !matches!(tt.ask(&Trait { of, args: env.clone() }, 0), Answer::No))) { continue }
                    match found { Some((k, _)) if all[k].3.is_none() => {} Some((k, _)) => { self.ambiguous(short, all[k].3?, (*of)?, at); return Some(ERR) } None => found = Some((i, want)) }
                }
                let Some((i, want)) = found else { continue };
                self.tt.unify(want, have);
                let (sym, f, env, of) = all.swap_remove(i);
                let text = std::str::from_utf8(short).unwrap_or("");
                if others && (stars > 0 || borrow.is_some()) || steps[..=stars].iter().any(|u| !(OF_OWNERS.contains(&text) && self.tt.owner(*u).is_some()) && self.in_rust(*u, text)) {
                    let m = format!("what leads to a `{}` has another method `{text}`, and which one goes first is not supported here; write `{}(..)`", self.show(steps[steps.len() - 1]), self.sigs.name(sym));
                    self.report("unsupported", at, m, None);
                    return Some(ERR);
                }
                if let Some(of) = of { let this = self.res(env[0]); self.must_be_sure(of, this, short, at) }
                return Some(self.call_method(id, n, name, Pick { callee: Callee { sym, f, env, says: vec![] }, stars: stars as _, borrow }, false, exp));
            }
        }
        None
    }

    /// Call a method that generic code or a trait gives, if there is one: a call of the function with
    /// the receiver as its first argument.
    pub(super) fn found_method(&mut self, id: u32, n: Node, exp: Exp) -> Option<Tv> {
        let name = self.name_before(n.b);
        let at = (name[2], name[3]);
        let short = if self.writes(n) { b"write_fmt" } else { self.p.src(at.0, at.1) };
        let t = self.res(self.c.tys[n.a as usize]);
        let pick = match self.planned(id) {
            Some(p) => {
                let env = p.env.iter().map(|t| self.tt.known(t)).collect();
                let Some(f) = self.sigs.function(p.sym) else { return Some(ERR) };
                return Some(self.call_method(id, n, name, Pick { callee: Callee { sym: p.sym, f, env, says: vec![] }, stars: p.stars, borrow: p.borrow }, true, exp));
            }
            None => { let pick = self.probe(t, short, at)?; if is_std(pick.callee.sym) && self.is_other_form(n, t, short, pick.callee.sym) { return None } pick }
        };
        Some(self.call_method(id, n, name, pick, false, exp))
    }
    /// Does the compiler itself have what is called, and the library only another form of it, as `v.get(1..3)` beside `v.get(1)`?
    /// This is asked where a trait of the program has a method of that name, also in the library, whose own form calls the one of the compiler.
    fn is_other_form(&mut self, n: Node, t: Tv, name: &[u8], sym: SymId) -> bool {
        let mut u = t;
        while let Some((_, to)) = self.pointee(u) { u = self.res(to) }
        self.tt.as_struct(u).is_none() && builtin::find(name, self.groups(u)).is_some() && self.own_or_led(u, name, true).is_some_and(|f| f.0 == sym) && self.is_built_in(n, u, name)
    }
    fn call_method(&mut self, id: u32, n: Node, name: [u32; NAME], pick: Pick<'s>, whole: bool, exp: Exp) -> Tv {
        let at = (name[2], name[3]);
        let callee = if whole { pick.callee } else { self.fresh(pick.callee.sym, pick.callee.f, pick.callee.env, [name[0], name[1]], at) };
        if !whole && callee.f.danger { self.careful(id, n, callee.f, at) }
        let callee = if callee.f.hides() { self.direct(callee) } else { callee };
        let (params, ret) = self.signature(&callee, at);
        if !whole && self.tt.is_object(self.res(callee.env.first().copied().unwrap_or(ERR))) { self.on_object(&callee, at) }
        for _ in 0..pick.stars { self.star(n.a) }
        let want = params.first().copied().unwrap_or(ERR);
        if let Some(kind) = pick.borrow {
            self.borrow(n.a, kind);
        }
        let (t, w) = (self.res(self.c.tys[n.a as usize]), self.res(want));
        if self.is_reference(w) { self.refer(n.a, t, w, true); } else { self.coerce(n.a, t, w); }
        // The receiver becomes the first argument.
        self.p.extra.extend(name);
        let b = self.p.extra.len() as u32;
        self.p.extra.push(n.a);
        self.p.extra.extend_from_within(n.b as usize..(n.b + n.c) as usize);
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.op, node.b, node.c) = (K::Call, 0, b, n.c + 1);
        let rest = Node { b: b + 1, ..n };
        self.pass_types(id, rest, (&params[1..], ret), at, exp);
        self.check_order(callee.sym, rest);
        self.c.calls.push(Called { node: id, key: self.key_of(id), sym: callee.sym, env: callee.env, stars: pick.stars, borrow: pick.borrow });
        if crate::lower::guarded_std_int(self.sigs, callee.sym).is_some() { self.heavy = true; }
        self.say(id, callee.says);
        ret
    }
    /// A method of a `dyn` must be one that it can have.
    fn on_object(&mut self, c: &Callee<'s>, at: (u32, u32)) {
        if c.f.params.first() != Some(&Type::Param(0)) { return }
        let m = format!("`{}` takes `self` by value, but the size of a `{}` is not known; take `&self` there", self.text(at), self.show(c.env[0]));
        self.report("unsized-value", at, m, None);
    }
    /// What the check of the generic function has found for this node.
    pub(super) fn planned(&self, id: u32) -> Option<&'c Planned> {
        let plan = self.plan?;
        let key = self.key_of(id);
        plan.calls.iter().find(|p| p.key == key)
    }
}
#[derive(PartialEq)]
enum Seen { All, ByTrait, No }
/// Is this built-in method one of a trait in Rust?
fn is_part_off_name(name: &[u8]) -> bool { matches!(name, b"split_off" | b"split_off_first" | b"split_off_last" | b"split_off_mut" | b"split_off_first_mut" | b"split_off_last_mut") }
fn of_a_trait(name: &str) -> bool { matches!(name, "clone" | "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "cmp" | "partial_cmp" | "to_string" | "to_owned" | "max" | "min" | "clamp") }
