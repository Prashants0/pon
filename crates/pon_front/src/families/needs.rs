//! What lasts as long as what, for the `where` of associated types with lifetimes of their own.
//!
//! rustc wants to read there what is known wherever the trait names the type: for each function that does in its parameters or
//! result, and for each `impl Trait` in that, what its `where` and its parameters say, and for each other associated type, its
//! own `where`. The type needs what all of them know. The bounds of a function do not count as such a place. An
//! `impl` must say it too, or it must follow from what the `impl` is for.
use super::{Family, Member, apart};
use crate::written::{ANON, BOUND, Generics, LINK, Lt, Of, STATIC, TraitRef, Type, last};
use crate::{AssocSig, ImplSig, Sig, Sigs, TraitSig};

/// A lifetime: one of `written`, or one that is not written, from `OPEN` on.
type Life = u32;
const OPEN: Life = 1000;
const FREE: Life = 1 << 30;
/// What must last if a type does.
#[derive(Clone, PartialEq)]
enum Part { Life(Life), Param(u8), /** An associated type, of whose parts nothing follows. */ Whole(Type) }
/// How well something is known.
type Sure = u8;
const NO: Sure = 0;
/// A struct has it in it, whose own `where` was not looked at.
const PERHAPS: Sure = 1;
const YES: Sure = 2;

/// The first lasts as long as the second.
struct Facts<'s> {
    sigs: &'s Sigs,
    all: Vec<(Part, Life, Sure)>,
    /// The number of the next lifetime that is not written, or the one that it is, in a result.
    next: Life,
    elided: Option<Option<Life>>,
    /// Does what is read have to be right, so that something follows from it?
    adds: bool,
    /// The type that is asked about, with the name of its trait.
    of: Option<(&'s str, &'s str)>,
    uses: Vec<Use>,
}
/// Where the type is named. `whose`: another type than `Self` has it, and perhaps in another trait.
struct Use { lives: Vec<Life>, types: Vec<Vec<Part>>, whose: bool }

impl<'s> Facts<'s> {
    fn new(sigs: &'s Sigs) -> Self { Facts { sigs, all: vec![], next: OPEN, elided: None, adds: true, of: None, uses: vec![] } }
    fn life(&mut self, l: Lt) -> Life {
        if l != ANON && l < BOUND { return l as Life }
        // Of one that `for<..>` brings along nothing is known.
        if l != ANON { return FREE + l as Life }
        if let Some(l) = self.elided { return l.unwrap_or(OPEN - 1) }
        self.next += 1;
        self.next - 1
    }
    /// What a `where` says.
    fn say(&mut self, g: &Generics) {
        for (a, b) in &g.outlives { self.all.push((Part::Life(*a as Life), *b as Life, YES)) }
        for (t, l) in &g.lasting { self.read(t, &mut vec![(*l as Life, YES)], &mut vec![]) }
    }
    fn note(&mut self, p: Part, over: &[(Life, Sure)], parts: &mut Vec<Part>) {
        if self.adds { for (l, sure) in over { self.all.push((p.clone(), *l, *sure)) } }
        parts.push(p);
    }
    /// `over`: the references around it. Its parts go to `parts`.
    fn read(&mut self, t: &Type, over: &mut Vec<(Life, Sure)>, parts: &mut Vec<Part>) {
        let depth = over.len();
        match t {
            Type::Ref(l, to) | Type::RefMut(l, to) => {
                let l = self.life(*l);
                self.note(Part::Life(l), over, parts);
                over.push((l, YES));
                self.read(to, over, parts);
            }
            Type::Param(p) => self.note(Part::Param(*p), over, parts),
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.read(t, over, parts),
            Type::Array(a) => self.read(&a.0, over, parts),
            Type::Tuple(all) => for t in all { self.read(t, over, parts) },
            Type::Result(both) => { self.read(&both.0, over, parts); self.read(&both.1, over, parts) }
            Type::Of(of) => {
                let lives: Vec<Life> = of.lives.iter().map(|l| self.life(*l)).collect();
                let asks = self.asks(of);
                for l in &lives { self.note(Part::Life(*l), over, parts) }
                if asks {
                    let before = over.len();
                    over.extend(lives.iter().chain([&(STATIC as Life)]).map(|l| (*l, PERHAPS)));
                    for l in &lives { self.note(Part::Life(*l), &over[before..], &mut vec![]) }
                }
                for t in &of.args { self.read(t, over, parts) }
            }
            Type::Dyn(of) => {
                if of.1 != LINK { let l = self.life(of.1); self.note(Part::Life(l), over, parts) }
                for l in &of.0.lives { let l = self.life(*l); self.note(Part::Life(l), over, parts) }
                for t in of.0.parts() { self.read(t, over, parts) }
            }
            // Something may follow from what stands in it.
            Type::Pointer(of) => {
                let before = parts.len();
                for t in of.parts() { self.read(t, over, parts) }
                let within: Vec<Part> = parts[before..].to_vec();
                if self.adds { for l in within.iter().filter_map(|p| if let Part::Life(l) = p { Some(*l) } else { None }) { for p in &within { self.all.push((p.clone(), l, PERHAPS)) } } }
            }
            Type::Assoc(a) => {
                self.note(Part::Whole(t.clone()), over, parts);
                let mut types = vec![vec![]];
                self.read(&a.0, &mut vec![], &mut types[0]);
                let (mut lives, mut named) = (vec![], None);
                if let Some(of) = &a.1 {
                    lives = of.lives.iter().map(|l| self.life(*l)).collect();
                    for t in &of.args { let mut p = vec![]; self.read(t, &mut vec![], &mut p); types.push(p) }
                    named = apart(&of.name);
                }
                if let (Some((owner, own)), Some((of, name))) = (named, self.of) && *a.2 == *name && (owner.is_empty() || last(owner) == last(of)) {
                    // Without the trait before it, all else is as in the trait itself.
                    if owner.is_empty() { types.truncate(1) }
                    let whose = a.0 != Type::Param(0) && owner.is_empty();
                    // Those of the trait come first, and are missing if nothing says them.
                    if lives.len() >= own { self.uses.push(Use { lives, types, whose }) }
                }
            }
            _ => {}
        }
        over.truncate(depth);
    }
    /// May a type of this name ask something of its parameters? Those of the library do only with lifetimes.
    fn asks(&self, of: &Of) -> bool {
        !of.lives.is_empty() || self.sigs.look(&of.name, false).is_some_and(|s| matches!(s.1, Sig::Struct(s) if s.generics.as_ref().is_some_and(|g| !g.lasting.is_empty())) || matches!(s.1, Sig::Alias(_)))
    }
    fn lasts(&self, p: &Part, l: Life) -> Sure {
        let forever = |p: &Part| *p == Part::Life(STATIC as Life);
        if *p == Part::Life(l) || forever(p) { return YES }
        for least in [YES, PERHAPS] {
            let mut found = vec![p.clone()];
            let mut i = 0;
            while i < found.len() {
                for (_, to, _) in self.all.iter().filter(|a| a.0 == found[i] && a.2 >= least).cloned().collect::<Vec<_>>() {
                    if to == l || to == STATIC as Life { return least }
                    if !found.contains(&Part::Life(to)) { found.push(Part::Life(to)) }
                }
                i += 1;
            }
        }
        // An associated type lasts if all does that it is made of.
        let Part::Whole(t) = p else { return NO };
        let mut within: Vec<Part> = t.lifetimes().into_iter().map(|l| Part::Life(if l == ANON { OPEN - 1 } else { l as Life })).collect();
        t.walk(&mut |t| if let Type::Param(p) = t { within.push(Part::Param(*p)) });
        self.all_last(&within, l)
    }
    fn all_last(&self, parts: &[Part], l: Life) -> Sure { parts.iter().map(|p| self.lasts(p, l)).min().unwrap_or(YES) }
}

/// For each parameter and then each lifetime of the type, how well it is known to last as long as each lifetime.
struct Table { types: usize, lives: usize, sure: Vec<Sure> }
impl Table {
    fn new(types: usize, lives: usize) -> Self { Table { types, lives, sure: vec![NO; (types + lives) * lives] } }
    fn at(&mut self, who: usize, l: usize) -> &mut Sure { &mut self.sure[who * self.lives + l] }
    /// What one function or type knows, from where it names it.
    fn fill(&mut self, facts: &Facts, outer: usize) {
        let whole = |u: &Use| self.lives - u.lives.len();
        let lives: Vec<(usize, Life)> = facts.uses.iter().flat_map(|u| {
            let given = whole(u);
            // As in the trait itself.
            let own = if given > 0 && !u.whose { 0..outer.min(given) } else { 0..0 };
            own.map(|i| (i, i as Life + crate::written::FIRST as Life)).chain(u.lives.iter().enumerate().map(move |(i, l)| (i + given, *l)))
        }).collect();
        let counts = |l: Life| l != STATIC as Life && l < FREE;
        for &(i, l) in lives.iter().filter(|l| counts(l.1)) {
            for u in &facts.uses {
                for p in 0..self.types {
                    let own = [Part::Param(p as u8)];
                    let sure = facts.all_last(u.types.get(p).map_or(&own[..], |t| t), l);
                    let at = self.at(p, i);
                    *at = sure.max(*at);
                }
            }
            for &(k, to) in lives.iter().filter(|k| counts(k.1) && k.1 != l) {
                let sure = facts.lasts(&Part::Life(l), to);
                let at = self.at(self.types + i, k);
                *at = sure.max(*at);
            }
        }
    }
}

/// What the `where` of the type `name` lacks, if anything.
pub(super) fn missing(sigs: &Sigs, whole: &str, t: &TraitSig, assoc: &[AssocSig], name: &str, f: &Family) -> Option<(&'static str, String)> {
    let outer = &t.around.gen_;
    let (types, lives) = (outer.types.len(), f.gen_.lives.len());
    // What all of them know that name the type of `Self`, and what the others may.
    let (mut all, mut others): (Option<Vec<Sure>>, Vec<Sure>) = (None, vec![NO; (types + lives) * lives]);
    let mut ask = |facts: &Facts| {
        if facts.uses.is_empty() { return }
        let mut table = Table::new(types, lives);
        table.fill(facts, outer.lives.len());
        if facts.uses.iter().all(|u| u.whose) { for (a, b) in others.iter_mut().zip(&table.sure) { *a = (*a).max(*b) } return }
        match &mut all { Some(all) => for (a, b) in all.iter_mut().zip(&table.sure) { *a = (*a).min(*b) }, None => all = Some(table.sure) }
    };
    let start = |more: &Generics| { let mut facts = Facts::new(sigs); facts.say(outer); facts.say(more); facts.of = Some((whole, name)); facts };
    let none = Generics::default();
    for m in &t.methods {
        let g = m.sig.generics.as_deref().unwrap_or(&none);
        // The parameters are right wherever it is called.
        let mut facts = start(g);
        let mut parts = vec![];
        for p in &m.sig.params { facts.read(p, &mut vec![], &mut parts) }
        let mut of_params = parts.iter().filter_map(|p| if let Part::Life(l) = p { Some(*l) } else { None });
        let elided = of_params.next().filter(|_| m.sig.has_self || of_params.next().is_none());
        (facts.adds, facts.elided) = (false, Some(elided));
        facts.read(&m.sig.ret, &mut vec![], &mut vec![]);
        ask(&facts);
        // What it hides is a type of its own, which knows the same.
        for of in &g.opaque {
            let mut facts = start(g);
            for p in &m.sig.params { facts.read(p, &mut vec![], &mut vec![]) }
            facts.uses.clear();
            (facts.adds, facts.elided) = (false, Some(elided));
            for t in of.iter().flat_map(TraitRef::parts) { facts.read(t, &mut vec![], &mut vec![]) }
            ask(&facts);
        }
    }
    for a in assoc.iter().filter(|a| *a.name != *name) {
        let mut facts = start(a.own.as_ref().map_or(&none, |f| &f.gen_));
        facts.adds = false;
        for t in a.bounds.iter().flat_map(TraitRef::parts) { facts.read(t, &mut vec![], &mut vec![]) }
        ask(&facts);
    }
    let mut declared = Facts::new(sigs);
    declared.say(outer);
    declared.say(&f.gen_);
    let all = all.unwrap_or_else(|| vec![NO; (types + lives) * lives]);
    for who in 0..types + lives {
        if outer.numbers.iter().any(|n| n.0 as usize == who) { continue }
        let (part, shown) = if who < types { (Part::Param(who as u8), if who == 0 { "Self" } else { &*outer.types[who] }) } else { (Part::Life((who - types) as Life + crate::written::FIRST as Life), &*f.gen_.lives[who - types]) };
        for l in 0..lives {
            let sure = if all[who * lives + l] == YES { YES } else { all[who * lives + l].max(others[who * lives + l].min(PERHAPS)) };
            if sure == NO || declared.lasts(&part, l as Life + crate::written::FIRST as Life) == YES { continue }
            let to = &f.gen_.lives[l];
            let what = format!("`type {name}<{}> where {shown}: {to};`", f.gen_.lives[outer.lives.len()..].join(", "));
            return Some(if sure == YES { ("missing-bound", format!("Rust wants to read here that `{shown}` lasts as long as {}: {what}", if who == 0 && lives == 1 { "the lifetime".into() } else { format!("`{to}`") })) }
                else { ("unsupported", format!("it is not clear if Rust wants to read here that `{shown}` lasts as long as `{to}`; say it: {what}")) });
        }
    }
    None
}

/// Says the type `m` of the `impl` `s` in its `where` all that the trait does in `there`, and nothing else? `life`: a lifetime
/// of the trait as one of the `impl`.
pub(super) fn same_where(sigs: &Sigs, s: &ImplSig, m: &Member, there: &Family, life: &dyn Fn(Lt) -> Lt) -> Result<(), (&'static str, String)> {
    let types: Vec<&Type> = [&s.around.this].into_iter().chain(&s.of.args).collect();
    let mut facts = Facts::new(sigs);
    facts.say(&s.around.gen_);
    let (mut starts, mut parts) = (vec![], vec![]);
    for t in &types {
        starts.push(facts.next);
        let mut own = vec![];
        facts.read(t, &mut vec![], &mut own);
        parts.push(own);
    }
    let lasting = || there.gen_.lasting.iter().map(|(ty, l)| match ty {
        Type::Param(i) if (*i as usize) < types.len() => Ok((*i as usize, life(*l))),
        _ => Err(("unsupported", format!("the `where` of the type `{}` in the trait is not supported", m.name))),
    });
    // First only with what the trait says of it.
    let before = facts.all.len();
    for (a, b) in &there.gen_.outlives { facts.all.push((Part::Life(life(*a) as Life), life(*b) as Life, YES)) }
    let next = facts.next;
    for ask in lasting() {
        let (i, l) = ask?;
        facts.next = starts[i];
        facts.read(types[i], &mut vec![(l as Life, YES)], &mut vec![]);
    }
    facts.next = next;
    let more = || ("wrong-signature", format!("the `where` of the type `{}` asks for more here than in the trait", m.name));
    let own = &m.of.gen_;
    if !own.bounds.is_empty() || own.outlives.iter().any(|(a, b)| facts.lasts(&Part::Life(*a as Life), *b as Life) != YES) { return Err(more()) }
    facts.adds = false;
    for (t, l) in &own.lasting {
        let mut parts = vec![];
        facts.read(t, &mut vec![], &mut parts);
        if facts.all_last(&parts, *l as Life) != YES { return Err(more()) }
    }
    // Then only with what is said here.
    facts.all.truncate(before);
    facts.adds = true;
    facts.say(own);
    let less = |sure: Sure| if sure == NO { ("missing-bound", format!("the trait says in its `where` what must last for the type `{}`, and that must be written here too", m.name)) } else { ("unsupported", format!("it is not clear if the `where` of the type `{}` holds here; write it as in the trait", m.name)) };
    for (a, b) in &there.gen_.outlives { let sure = facts.lasts(&Part::Life(life(*a) as Life), life(*b) as Life); if sure != YES { return Err(less(sure)) } }
    for ask in lasting() { let (i, l) = ask?; let sure = facts.all_last(&parts[i], l as Life); if sure != YES { return Err(less(sure)) } }
    Ok(())
}
