//! Associated types that have lifetimes of their own, as `type Edges<'a>: Iterator where Self: 'a;` in a trait `Graph`.
//!
//! Each becomes a trait of its own, `trait Graph@Edges<'a> where Self: 'a { type Edges: Iterator; }`, which `Graph` asks for
//! with every lifetime: `trait Graph: for<'a> Graph@Edges<'a>`. An `impl` of `Graph` becomes two in the same way, and
//! `T::Edges<'x>` is `<T as Graph@Edges<'x>>::Edges`. This is done right after a file is read, like the defaults of
//! parameters, so that nobody else has to know of it. No name in a program has an `@`.
use crate::instance::subst_type;
use crate::written::{ANON, Around, BOUND, Bound, FIRST, Few, Generics, Lt, STATIC, TraitRef, Type, last};
use crate::{AssocSig, Diag, FnSig, ImplSig, Item, Sig, Sigs, TraitSig, diag};
use std::sync::Arc;

/// What a trait says of such a type.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Family {
    /// All of the trait and what the type declares, whose lifetimes have the numbers after those of the trait.
    pub gen_: Generics,
    pub at: (u32, u32),
}
/// What an `impl` says that it is.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Member { pub name: Box<str>, pub ty: Type, pub of: Family }

/// Between the name of a trait and that of the type. As it is written, a number stands there: how many of the lifetimes are
/// those of the type, and the name of the trait may be missing.
pub const SEP: char = '@';
const MAX_DEPTH: u32 = 16;

/// Is this the name of such a trait?
pub fn is_family(name: &str) -> bool { name.contains(SEP) }
/// `T::Name<'x>` as it is written, where `of` is what stands before the `>` in `<T as Trait>`.
pub fn written(of: Option<TraitRef>, lives: Vec<Lt>) -> TraitRef {
    let mut of = of.unwrap_or_else(|| TraitRef { name: "".into(), lives: vec![], args: vec![], assoc: vec![] });
    of.name = format!("{}{SEP}{}", of.name, lives.len()).into();
    of.lives.extend(lives);
    of
}
/// The trait that it is made of.
pub fn of(name: &str) -> &str { name.split(SEP).next().unwrap_or(name) }
/// How it is shown: `Graph::Edges`.
pub fn shown(name: &str) -> Option<String> {
    let (of, own) = name.split_once(SEP)?;
    if own.parse::<u32>().is_ok() || own.is_empty() { None } else { Some(format!("{}::{own}", last(of))) }
}
fn apart(name: &str) -> Option<(&str, usize)> { let (of, n) = name.split_once(SEP)?; Some((of, n.parse().ok()?)) }

/// The names of such types in the trait `of` and in those that it asks for, or those of ordinary ones: with which trait.
fn having(sigs: &Sigs, of: &TraitRef, this: &Type, name: &str, family: bool, depth: u32, all: &mut Vec<TraitRef>) {
    let Some((_, Sig::Trait(t))) = sigs.look(&of.name, false) else { return };
    if depth > MAX_DEPTH { return }
    let has = if family { t.families.iter().any(|f| *f.0 == *name) } else { t.assoc.iter().any(|a| *a.name == *name) };
    if has {
        let mut of = of.clone();
        of.assoc.clear();
        if !all.contains(&of) { all.push(of) }
        return;
    }
    let args = [&[this.clone()], &of.args[..]].concat();
    for s in &t.supers {
        if is_family(&s.name) { continue }
        let s = subst_type(&Type::Assoc(Box::new((Type::default(), Some(s.clone()), "".into()))), &of.lives, &args);
        if let Type::Assoc(a) = s && let Some(s) = a.1 { having(sigs, &s, this, name, family, depth + 1, all) }
    }
}
/// Which trait `this::name` is of, by what `g` says of `this`. None if that is not just one.
fn meant(sigs: &Sigs, g: &Generics, this: &Type, name: &str, family: bool) -> Option<TraitRef> {
    let mut all = vec![];
    let around = g.around.as_ref();
    for b in g.bounds.iter().chain(around.iter().flat_map(|a| &a.gen_.bounds)).filter(|b| b.ty == *this) { having(sigs, &b.of, this, name, family, 0, &mut all) }
    if let Some(of) = around.filter(|a| a.this == *this).and_then(|a| a.of.as_ref()) { having(sigs, of, this, name, family, 0, &mut all) }
    // Those that are for every lifetime do not say which one is meant.
    if all.len() == 1 && !all[0].lives.iter().any(|l| *l >= BOUND) { all.pop() } else { None }
}
/// Give `<T as ..>::name` the trait that has this type. `g`: what is known where it stands. `above`: it may be one that this
/// trait asks for.
pub(crate) fn find(sigs: &Sigs, g: &Generics, this: &Type, of: &mut TraitRef, name: &str, above: bool) {
    let Some((written, own)) = apart(&of.name) else { return };
    let (given, lives) = of.lives.split_at(of.lives.len() - own);
    let mut found = if written.is_empty() { meant(sigs, g, this, name, true) } else {
        let mut all = vec![];
        let of = TraitRef { name: written.into(), lives: given.to_vec(), args: of.args.clone(), assoc: vec![] };
        // `Self::Name` in an `impl` may also mean one of a trait that this one asks for.
        having(sigs, &of, this, name, true, 0, &mut all);
        all.retain(|f| above || f.name == of.name || g.around.as_ref().is_some_and(|a| a.this == *this));
        if all.len() == 1 { all.pop() } else { None }
    };
    let Some(f) = &mut found else { return };
    let Some((_, Sig::Trait(t))) = sigs.look(&f.name, false) else { return };
    if !t.families.iter().any(|x| *x.0 == *name && x.1 as usize == own) { return }
    if f.lives.is_empty() { f.lives = vec![ANON; t.around.gen_.lives.len()] }
    of.lives = [&f.lives[..], lives].concat();
    of.args = std::mem::take(&mut f.args);
    of.name = name_of(&f.name, name);
    of.assoc.clear();
}
fn name_of(of: &str, own: &str) -> Box<str> { format!("{of}{SEP}{own}").into() }

/// Make traits of them. This comes before the defaults are filled in.
#[cold]
#[inline(never)]
pub(crate) fn split(items: &mut Vec<Item>) -> Result<(), Vec<Diag>> {
    let mut sigs = Sigs::new();
    // The traits first say which ones they have.
    for i in items.iter_mut() {
        if let Sig::Trait(t) = &mut i.sig {
            let own: Vec<_> = t.assoc.iter().filter_map(|a| Some((a.name.clone(), (a.own.as_ref()?.gen_.lives.len() - t.around.gen_.lives.len()) as u8))).collect();
            if !own.is_empty() { t.families = Few(Some(Box::new(own))) }
        }
    }
    for i in items.iter() { let s = sigs.intern(&i.name); sigs.set(s, Some(i.sig.clone())) }
    let (mut diags, mut more) = (vec![], vec![]);
    for i in items.iter_mut() {
        let place = (i.end, i.line, i.col);
        let mut add = |name: String, sig: Sig, at: (u32, u32)| more.push(Item { name, sig, start: at.0, end: place.0.max(at.1), line: place.1, col: place.2, is_test: false, expects: Default::default(), testing: i.testing, within: i.within.clone(), allows: i.allows });
        match &mut i.sig {
            Sig::Trait(t) if !t.families.is_empty() => {
                let own: Vec<AssocSig> = t.assoc.extract_if(.., |a| a.own.is_some()).collect();
                for a in own {
                    let Some(f) = a.own.clone() else { continue };
                    if let Some(m) = missing(t, &a.name, &f) { diags.push(diag(m.0, f.at.0, f.at.1, m.1)) }
                    let name = name_of(&i.name, &a.name);
                    let (sig, of) = trait_for(&name, t, a, &f);
                    t.supers.push(of);
                    add(name.into(), Sig::Trait(sig), (i.start, i.end));
                }
            }
            Sig::Impl(s) => {
                let own: Vec<Member> = std::mem::take(&mut s.families).0.map_or(vec![], |f| *f);
                let Some((_, Sig::Trait(t))) = sigs.look(&s.of.name, false) else {
                    if let Some(m) = own.first() { diags.push(diag("not-in-trait", m.of.at.0, m.of.at.1, format!("the trait `{}` has no type `{}` with lifetimes", last(&s.of.name), m.name))) }
                    continue;
                };
                let mut types = vec![];
                for (name, count) in t.families.iter() {
                    let Some(m) = own.iter().find(|m| m.name == *name) else {
                        let at = (i.start, i.start + 4);
                        diags.push(if s.assoc.iter().any(|a| a.0 == *name) { diag("wrong-count", at.0, at.1, format!("the type `{name}` has {count} lifetime{0} in the trait `{1}`, so it must have {2} here too", if *count == 1 { "" } else { "s" }, last(&s.of.name), if *count == 1 { "it" } else { "them" })) }
                            else { diag("missing-type", at.0, at.1, format!("this does not say what the type `{name}` of `{}` is", last(&s.of.name))) });
                        continue;
                    };
                    let Some(there) = t.assoc.iter().find(|a| a.name == *name).and_then(|a| a.own.as_ref()) else { continue };
                    match impl_for(s, t, m, there, *count as usize) {
                        Ok((name, sig)) => { types.push((m.name.clone(), m.ty.clone())); add(name, Sig::Impl(sig), (i.start, i.end)) }
                        Err((code, text)) => diags.push(diag(code, m.of.at.0, m.of.at.1, text)),
                    }
                }
                for m in own.iter().filter(|m| !t.families.iter().any(|f| f.0 == m.name)) {
                    diags.push(if t.assoc.iter().any(|a| a.name == m.name) { diag("wrong-count", m.of.at.0, m.of.at.1, format!("the type `{}` has no lifetimes in the trait `{}`", m.name, last(&s.of.name))) }
                        else { diag("not-in-trait", m.of.at.0, m.of.at.1, format!("the trait `{}` has no type `{}`", last(&s.of.name), m.name)) });
                }
                if !types.is_empty() { s.types = Few(Some(Box::new(types))) }
            }
            _ => {}
        }
    }
    if !diags.is_empty() { return Err(diags) }
    // Those of modules stand before the table.
    let last = items.len() - items.last().is_some_and(|i| matches!(i.sig, Sig::Modules(_))) as usize;
    items.splice(last..last, more);
    Ok(())
}
/// `own` is of `Trait` itself: write that before it, for a place where only the new trait is around.
fn say_trait(t: &mut Type, this: &Type, of: &TraitRef, sigs: &dyn Fn(&str) -> bool) {
    each(t, &mut |t| if let Type::Assoc(a) = t && a.0 == *this && a.1.as_ref().is_none_or(|w| w.name == of.name) && sigs(&a.2) { a.1 = Some(TraitRef { assoc: vec![], ..of.clone() }) });
}
/// Every type in it, and it itself at the end.
fn each(t: &mut Type, f: &mut dyn FnMut(&mut Type)) {
    let of = |of: &mut TraitRef, f: &mut dyn FnMut(&mut Type)| for t in of.args.iter_mut().chain(of.assoc.iter_mut().map(|a| &mut a.1)) { each(t, f) };
    match t {
        Type::Of(o) => for a in &mut o.args { each(a, f) },
        Type::Assoc(a) => { each(&mut a.0, f); if let Some(o) = &mut a.1 { of(o, f) } }
        Type::Array(a) => each(&mut a.0, f),
        Type::Slice(t) | Type::Ref(_, t) | Type::RefMut(_, t) | Type::Vec(t) | Type::Option(t) => each(t, f),
        Type::Tuple(parts) => for p in parts { each(p, f) },
        Type::Result(both) => { each(&mut both.0, f); each(&mut both.1, f) }
        Type::Pointer(o) => of(o, f),
        Type::Dyn(o) => of(&mut o.0, f),
        _ => {}
    }
    f(t)
}
/// The trait `name` with its own parameters, which are those in `g`.
pub(crate) fn itself(name: &str, g: &Generics) -> TraitRef {
    TraitRef { name: name.into(), lives: (0..g.lives.len() as u8).map(|i| FIRST + i).collect(), args: (1..g.types.len() as u8).map(Type::Param).collect(), assoc: vec![] }
}
/// The trait for the type `a` of `t`, and how `t` asks for it.
fn trait_for(name: &str, t: &TraitSig, mut a: AssocSig, f: &Family) -> (TraitSig, TraitRef) {
    let outer = &t.around.gen_;
    let mut g = Generics { lives: f.gen_.lives.clone(), types: outer.types.clone(), numbers: outer.numbers.clone(), ..Generics::default() };
    g.outlives = outer.outlives.iter().chain(&f.gen_.outlives).copied().collect();
    g.lasting = outer.lasting.iter().chain(&f.gen_.lasting).cloned().collect();
    g.loose = outer.loose.clone();
    let itself = itself(name, &g);
    let args = itself.args.clone();
    // What has it has the whole trait too: the bounds may say `Self::Other`.
    let whole = outer.bounds[0].of.clone();
    let of = |n: &str| t.assoc.iter().any(|a| *a.name == *n);
    let mut uses = false;
    for b in &mut a.bounds { for t in b.args.iter_mut().chain(b.assoc.iter_mut().map(|a| &mut a.1)) { each(t, &mut |t| uses |= matches!(t, Type::Assoc(_))); say_trait(t, &Type::Param(0), &whole, &of) } }
    g.bounds.push(Bound { ty: Type::Param(0), of: itself });
    if uses { g.bounds.push(Bound { ty: Type::Param(0), of: whole }) }
    g.bounds.extend(outer.bounds[1..].iter().cloned());
    let count = outer.lives.len();
    let asked = TraitRef { name: name.into(), lives: (0..count as u8).map(|i| FIRST + i).chain((0..(f.gen_.lives.len() - count) as u8).map(|i| BOUND + i)).collect(), args, assoc: vec![] };
    a.own = None;
    (TraitSig { around: Arc::new(Around { gen_: g, this: Type::Param(0), of: None }), supers: vec![], assoc: vec![a], methods: vec![], families: Few::default() }, asked)
}
/// The `impl` of such a trait, for the type `m` in `s`.
fn impl_for(s: &ImplSig, t: &TraitSig, m: &Member, there: &Family, count: usize) -> Result<(String, ImplSig), (&'static str, String)> {
    let outer = &s.around.gen_;
    let has = m.of.gen_.lives.len() - outer.lives.len();
    if has != count { return Err(("wrong-count", format!("the type `{}` has {count} lifetime{} in the trait, but {has} here", m.name, if count == 1 { "" } else { "s" }))) }
    let from = t.around.gen_.lives.len();
    let own = |l: Lt, from: usize| (l >= FIRST && l as usize >= FIRST as usize + from).then(|| l - FIRST - from as Lt);
    let mut g = Generics { around: None, opaque: vec![], ..outer.clone() };
    g.lives = m.of.gen_.lives.clone();
    // What the trait asks for, in the names of this `impl`: nothing more can be asked for here.
    let life = |l: Lt| match own(l, from) { Some(k) => FIRST + (outer.lives.len() as Lt) + k, None if l >= FIRST => s.of.lives.get((l - FIRST) as usize).copied().unwrap_or(STATIC), None => l };
    let mut most = Generics { outlives: there.gen_.outlives.iter().map(|(a, b)| (life(*a), life(*b))).collect(), ..Generics::default() };
    for (ty, l) in &there.gen_.lasting {
        let Type::Param(i) = ty else { return Err(("unsupported", format!("the `where` of the type `{}` in the trait is not supported", m.name))) };
        lasts(if *i == 0 { &s.around.this } else { s.of.args.get(*i as usize - 1).unwrap_or(&s.around.this) }, life(*l), &mut most);
    }
    // But what is needed here must be written here again.
    let mut asks = Generics { outlives: m.of.gen_.outlives.clone(), ..Generics::default() };
    for (ty, l) in &m.of.gen_.lasting { lasts(ty, *l, &mut asks) }
    if !m.of.gen_.bounds.is_empty() || !asks.outlives.iter().all(|o| most.outlives.contains(o)) || !asks.lasting.iter().all(|a| most.lasting.contains(a)) {
        return Err(("wrong-signature", format!("the `where` of the type `{}` asks for more here than in the trait", m.name)));
    }
    g.outlives.extend(asks.outlives);
    g.lasting.extend(asks.lasting);
    let mut of = s.of.clone();
    of.name = name_of(&of.name, &m.name);
    if of.lives.is_empty() && from > 0 { return Err(("unsupported", "write the lifetimes of the trait in the header of this `impl`".into())) }
    of.lives.extend((0..count as u8).map(|i| FIRST + outer.lives.len() as Lt + i));
    of.assoc.clear();
    let mut ty = m.ty.clone();
    say_trait(&mut ty, &s.around.this, &s.of, &|n| t.assoc.iter().any(|a| *a.name == *n && a.own.is_none()));
    let mut name = "<".to_string();
    s.around.this.write_whole(&mut name);
    name += " as ";
    of.write_whole(&mut name);
    name += ">";
    Ok((name, ImplSig { around: Arc::new(Around { gen_: g, this: s.around.this.clone(), of: Some(of.clone()) }), of, assoc: vec![(m.name.clone(), ty)], methods: vec![], families: Few::default(), types: Few::default() }))
}
/// All in `t` lasts as long as `l`.
fn lasts(t: &Type, l: Lt, g: &mut Generics) {
    for a in t.lifetimes() { if a >= FIRST && a < crate::written::LINK && !g.outlives.contains(&(a, l)) { g.outlives.push((a, l)) } }
    let mut all = vec![];
    t.walk(&mut |t| if let Type::Param(_) = t { all.push((t.clone(), l)) });
    for a in all { if !g.lasting.contains(&a) { g.lasting.push(a) } }
}

/// rustc wants `where Self: 'a` if that is known wherever the functions of the trait name the type. If it is not there, what
/// is wrong.
fn missing(t: &TraitSig, name: &str, f: &Family) -> Option<(&'static str, String)> {
    let from = t.around.gen_.lives.len();
    // Each lifetime of the type, with what it stands for in each function that names it.
    for k in 0..f.gen_.lives.len() - from {
        let own = FIRST + (from + k) as Lt;
        for p in 0..t.around.gen_.types.len() {
            let ty = Type::Param(p as u8);
            if f.gen_.lasting.iter().any(|l| l.0 == ty && l.1 == own) { continue }
            let (mut named, mut known) = (false, true);
            for m in &t.methods { uses(&m.sig, name, k, &mut |sig, l| { named = true; known &= may_know(sig, &ty, l) }) }
            if named && known {
                let shown = if p == 0 { "Self" } else { &t.around.gen_.types[p] };
                return Some(("missing-bound", format!("Rust wants to read here that `{shown}` lasts as long as the lifetime: `type {name}<{0}> where {shown}: {0};`", f.gen_.lives[from + k])));
            }
        }
    }
    None
}
/// Call `f` with each lifetime that the function `sig` gives the type `name` as its number `k`.
fn uses(sig: &FnSig, name: &str, k: usize, f: &mut dyn FnMut(&FnSig, Lt)) {
    let mut look = |t: &Type| t.walk(&mut |t| if let Type::Assoc(a) = t && a.0 == Type::Param(0) && *a.2 == *name && let Some(of) = &a.1 && let Some((_, own)) = apart(&of.name) && let Some(l) = of.lives[of.lives.len() - own..].get(k) { f(sig, *l) });
    for t in sig.params.iter().chain([&sig.ret]) { look(t) }
    for g in &sig.generics { for of in g.opaque.iter().flatten() { of.parts().for_each(&mut look) } for b in &g.bounds { look(&b.ty); b.of.parts().for_each(&mut look) } }
}
/// Could it be known in this function that `ty` lasts as long as `l`? A parameter that has both in it may say so.
fn may_know(sig: &FnSig, ty: &Type, l: Lt) -> bool {
    if l == STATIC { return sig.generics.iter().any(|g| g.lasting.iter().any(|a| a.0 == *ty)) }
    let mut longer = vec![l];
    if let Some(g) = &sig.generics {
        while let Some(o) = g.outlives.iter().find(|o| longer.contains(&o.1) && !longer.contains(&o.0)) { longer.push(o.0) }
        if g.lasting.iter().any(|a| a.0 == *ty && (longer.contains(&a.1) || a.1 == STATIC)) { return true }
    }
    sig.params.iter().any(|p| {
        let mut has = false;
        p.walk(&mut |t| has |= t == ty);
        // One that is not written in the result is that of a parameter.
        has && (p.lifetimes().iter().any(|x| longer.contains(x)) || l == ANON && !p.lifetimes().is_empty())
    })
}
