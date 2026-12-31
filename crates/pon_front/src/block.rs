//! Traits and `impl` blocks as a whole: does what is in them fit together?
//!
//! The functions in them are items of their own and checked like others. Here is what only the
//! block shows: that an `impl` has all that its trait wants and nothing else, that each function
//! can be called as the trait says, and that no other `impl` is for the same types.
use crate::instance::{self, is_std};
use crate::parse::Parser;
use crate::traits::{Answer, Trait, Want};
use crate::types::*;
use crate::written::{ANON, BOUND, FIRST, Generics, LINK, Lt, STATIC};
use crate::{flow, AliasSig, FnSig, ImplSig, Known, Prim, Sig, Sigs, StructSig, TraitSig, Type, diag, lex};
use pon_ir::SymId;
use std::collections::{HashMap, HashSet};

/// Check the item `sym`, whose header the lexer has reached.
pub fn check(p: &mut Parser, tt: &mut Types, sym: SymId, text: &str) {
    let Some(sig) = tt.sigs.signature(sym) else { return };
    let start = p.lx.start;
    while !matches!(p.lx.tok, lex::T::LBrace | lex::T::Semi | lex::T::Eof | lex::T::Bad) { p.lx.next() }
    let at = (start, p.lx.prev_end.max(start));
    let (wrong, r) = look(tt, sym, sig, at);
    if let Sig::Impl(_) = sig { tt.sigs.keep_fits(sym, wrong.is_empty() && r.is_ok() && !tt.blocked && !tt.is_over()) }
    match r {
        Err(Trouble::Cycle(_)) if let Sig::Alias(a) = sig => {
            tt.blocked = true;
            // Of a circle that this only leads to, those in it tell.
            match circle(tt, sym, a) {
                Some(true) => p.diags.push(diag("recursive-type", at.0, at.1, format!("`{}` is only another name, so it cannot stand in its own type; declare a struct for that", tt.sigs.name(sym)))),
                Some(false) => {}
                None => tt.goes_on(Over::Chain),
            }
        }
        Err(t) => tt.report(t, at, text.as_bytes(), &mut p.diags),
        Ok(()) => {}
    }
    p.diags.extend(wrong.into_iter().map(|(code, m)| diag(code, at.0, at.1, m)));
}
/// The aliases in this one.
fn inside<'s>(tt: &Types<'s>, a: &'s AliasSig) -> Vec<(SymId, &'s AliasSig)> {
    let mut found = vec![];
    a.ty.walk(&mut |t| {
        let name = match t { Type::Named(n) => n, Type::Of(of) => &of.name, _ => return };
        if let Some((sym, Sig::Alias(a))) = tt.look(name) { found.push((sym, a)) }
    });
    found
}
/// Do the names of types in this one lead back to it? Not farther than types may go: for each alias of a long chain
/// that would be all of the others.
fn in_itself<'s>(tt: &Types<'s>, sym: SymId, a: &'s AliasSig) -> bool {
    let (mut now, mut met) = (inside(tt, a), HashSet::new());
    for _ in 0..crate::MAX_LEVELS {
        let mut next = vec![];
        for (s, a) in now { if s == sym { return true } if met.insert(s) { next.extend(inside(tt, a)) } }
        if next.is_empty() { break }
        now = next;
    }
    false
}
/// Do they lead in any circle, and is it in that itself?
fn circle<'s>(tt: &Types<'s>, sym: SymId, a: &'s AliasSig) -> Option<bool> {
    let inside = |a| inside(tt, a);
    // The way to where it looks now, and whether it is done with one.
    let (mut way, mut done, mut any) = (vec![(sym, inside(a))], HashMap::from([(sym, false)]), None);
    while let Some((at, rest)) = way.last_mut() {
        let Some((next, a)) = rest.pop() else { done.insert(*at, true); way.pop(); continue };
        if next == sym { return Some(true) }
        match done.get(&next) { Some(false) => any = Some(false), Some(true) => {} None => { done.insert(next, false); way.push((next, inside(a))) } }
    }
    any
}
/// See `Sigs::fits`.
pub fn fits(sym: SymId, sigs: &Sigs) -> bool { as_needed(|| fits_once(sym, sigs)) }
fn fits_once(sym: SymId, sigs: &Sigs) -> bool {
    let (mut tt, Some(sig)) = (Types::new(sigs), sigs.signature(sym)) else { return false };
    tt.tests = sigs.sees_tests(sym);
    let (wrong, r) = look(&mut tt, sym, sig, (0, 0));
    wrong.is_empty() && r.is_ok() && !tt.blocked && !tt.is_over()
}
fn look<'s>(tt: &mut Types<'s>, sym: SymId, sig: &'s Sig, at: (u32, u32)) -> (Vec<(&'static str, String)>, Result<(), Trouble>) {
    tt.at = at;
    if let Err(t) = tt.enter(sym, 0) { return (vec![], Err(t)) }
    let mut c = Block { tt, at, wrong: vec![] };
    let r = match sig {
        Sig::Trait(t) => c.is_trait(sym, t),
        Sig::Impl(s) => c.is_impl(sym, s),
        Sig::Alias(a) => c.is_alias(sym, a),
        _ => Ok(()),
    };
    (c.wrong, r)
}

struct Block<'t, 's> { tt: &'t mut Types<'s>, at: (u32, u32), wrong: Vec<(&'static str, String)> }

/// Which of a function's own lifetimes only the result or a bound names: these are parameters of the function itself, and the others
/// new for each call.
fn early(f: &FnSig, g: &Generics, around: &Generics) -> Vec<usize> {
    (around.lives.len()..g.lives.len()).filter(|i| {
        let l = FIRST + *i as Lt;
        let has = |t: &Type| t.lifetimes().contains(&l);
        // What an associated type of a parameter is may be the same for every lifetime.
        has(&f.ret) && !f.params.iter().any(|t| t.lifetimes_in(false).contains(&l)) || g.outlives.iter().any(|o| o.0 == l || o.1 == l) || g.lasting.iter().any(|o| o.1 == l || has(&o.0))
            || g.bounds.iter().any(|b| has(&b.ty) || b.of.lives.contains(&l) || b.of.parts().any(has))
    }).map(|i| i - around.lives.len()).collect()
}
/// A lifetime in the function of a trait or `impl`: `STATIC`, one of the `impl` from `FIRST` on, one that the
/// function declares from `OWN` on, or one that is not written.
type Life = u32;
const OWN: Life = 1 << 10;
const HERE: Life = 1 << 20;

/// How the signature of a function in the `impl` is to be read, or that of the one in its trait.
struct View<'v> {
    sig: &'v ImplSig, in_trait: bool,
    /// How many lifetimes and types the block around it declares.
    lives: usize, types: usize,
    std: bool,
    /// The number of the last one that was not written.
    last: Life,
    /// The first of these lasts as long as the second, because a reference leads to it.
    behind: Vec<(Life, Life)>,
    /// Can what is looked at now be used only with just this lifetime, not with a longer one?
    exact: bool,
    /// In an alias: what its lifetimes and types stand for.
    alias: Option<(Vec<Life>, Vec<Vec<(Life, bool)>>)>,
}
impl View<'_> {
    fn life(&self, l: Lt) -> Life {
        if l < FIRST { return l as Life }
        let i = (l - FIRST) as usize;
        if let Some(a) = &self.alias { return a.0.get(i).copied().unwrap_or(STATIC as Life) }
        if i >= self.lives { return OWN + (i - self.lives) as Life }
        if self.in_trait { self.sig.of.lives.get(i).map_or(STATIC as Life, |l| *l as Life) } else { l as Life }
    }
}

impl<'s> Block<'_, 's> {
    fn say(&mut self, code: &'static str, m: String) { self.wrong.push((code, m)) }

    fn is_alias(&mut self, sym: SymId, a: &AliasSig) -> Result<(), Trouble> {
        // With arguments, it could grow until that is what is wrong.
        if in_itself(self.tt, sym, a) { return Err(Trouble::Cycle(sym)) }
        if !self.tt.frame.std && let Some(t) = self.tt.leaves(&a.ty, true) { return Err(t) }
        // What it asks for is looked at where the alias is used, as only there is known for what it stands.
        let asks = |r: Result<Tv, Trouble>| if matches!(r, Err(Trouble::Report("missing-trait", ..))) { Ok(()) } else { r.map(|_| ()) };
        asks(self.tt.resolve_unsized(&a.ty))?;
        // Whoever uses the name is one level further away.
        let env = self.tt.frame.env.clone();
        asks(self.tt.with(sym, env))?;
        let Some(g) = &a.generics else { return Ok(()) };
        self.tt.check_defaults(g)?;
        for (i, name) in g.types.iter().enumerate() {
            let mut used = g.is_number(i);
            a.ty.walk(&mut |t| used |= *t == Type::Param(i as u8));
            if !used { self.say("unused-parameter", format!("`{name}` is not used in this type; leave it out")) }
        }
        Ok(())
    }

    fn is_trait(&mut self, sym: SymId, t: &TraitSig) -> Result<(), Trouble> {
        let this = self.tt.frame.env[0];
        let mut path = vec![sym];
        if self.leads_back(sym, &mut path) {
            self.say("recursive-type", format!("the trait `{}` asks for itself", self.tt.sigs.name(sym)));
            return Ok(());
        }
        // Whether `Self` as a default has a size is asked where the trait is named.
        self.tt.check_defaults(&t.around.gen_)?;
        // `Self` has a size only if the trait says so. That is known now that all it asks for is.
        if is_param(this) && !is_std(sym) && !self.tt.givens.iter().any(|g| instance::is_sized(g.of) && g.args[0] == this) { self.tt.params[(this - PARAM) as usize].loose = true }
        for s in &t.supers { let (is, assoc) = self.tt.trait_ref(this, s)?; self.tt.gives_lives(s, true)?; self.tt.declares_all(&is, &assoc)?; }
        self.formed(|tt| t.supers.iter().find_map(|s| tt.ill_formed_bound(&Type::Param(0), s)).or_else(|| tt.ill_formed_bounds(&t.around.gen_.bounds[1..])).or_else(|| tt.said_twice(&t.around.gen_.bounds)));
        if !is_std(sym) { for b in &t.around.gen_.bounds[1..] { let of = self.tt.resolve_unsized(&b.ty)?; self.tt.trait_ref(of, &b.of)?; } }
        for a in &t.assoc { for b in &a.bounds {
            // Of the type itself, only whether it has a size matters here.
            let (is, assoc) = self.tt.trait_ref(if a.loose { this } else { UNIT }, b)?;
            self.tt.gives_lives(b, true)?;
            self.tt.declares_all(&is, &assoc)?;
            self.formed(|tt| tt.ill_formed_trait(&Trait { of: is.of, args: [&[UNIT], &is.args[1..]].concat() }, &assoc));
        } }
        if !is_std(sym) && self.wrong.is_empty() && !self.tt.blocked && self.tt.trait_demands(t) && let Err((code, m)) = flow::formed(self.tt, sym, flow::Header::Trait(t), self.at) { self.say(code, m) }
        for m in &t.methods {
            // Only the whole of what it gives, so that it is clear what of an `impl` stands for it.
            if m.sig.generics.as_ref().is_some_and(|g| !g.opaque.is_empty() && !(g.opaque.len() == 1 && m.sig.ret == Type::Opaque(0))) { self.say("unsupported", format!("`impl Trait` as a part of the result of `{}` is not supported in a trait; use an associated type", m.name)) }
        }
        Ok(())
    }
    fn formed(&mut self, wrong: impl FnOnce(&mut Types<'s>) -> Option<String>) {
        if self.tt.frame.std { return }
        if let Some(m) = wrong(self.tt) { self.say(crate::formed::code(&m), m) }
    }
    fn leads_back(&self, sym: SymId, path: &mut Vec<SymId>) -> bool {
        let Some(t) = self.tt.trait_sig(sym) else { return false };
        t.supers.iter().any(|s| self.tt.look_trait(&s.name, is_std(sym)).is_some_and(|s| {
            if path.contains(&s) { return s == path[0] }
            path.push(s);
            self.leads_back(s, path)
        }))
    }

    fn is_impl(&mut self, sym: SymId, s: &'s ImplSig) -> Result<(), Trouble> {
        let this = self.tt.resolve_unsized(&s.around.this)?;
        let (is, _) = self.tt.trait_ref(this, &s.of)?;
        self.tt.gives_lives(&s.of, true)?;
        if !is_std(sym) && let Some(t) = self.tt.leaves(&s.around.this, true) { return Err(t) }
        let trait_ = self.tt.sigs.name(is.of);
        let Some(t) = self.tt.trait_sig(is.of) else { return Ok(()) };
        if !is_std(sym) && is_std(is.of) && trait_ == "IsTerminal" {
            return Err(Trouble::Report("unsupported", "IsTerminal cannot be implemented outside std".into(), None));
        }
        if instance::calls(is.of).is_some() { return Err(Trouble::Report("unsupported", format!("`{trait_}` cannot be implemented; use a method, or a closure"), None)) }
        // What is indexed is looked at without the references to it.
        if (self.tt.is_ref(is.args[0]) || is.args[0] == REF_STR) && ["Index", "IndexMut"].iter().any(|n| instance::std_item(n).is_some_and(|t| t.0 == is.of)) {
            return Err(Trouble::Report("unsupported", format!("`{trait_}` for a reference is not supported; write it for the type itself, or use a method"), None));
        }
        self.may_implement(&is)?;
        let marker = self.tt.auto_trait(is.of) != 0;
        if s.danger != marker {
            let m = if marker { format!("`{trait_}` promises something that the compiler cannot check, so this must be an `unsafe impl`") } else { format!("`{trait_}` is not an unsafe trait, so this is just an `impl`") };
            self.say("unsafe-impl", m);
        }
        if marker && !is_std(sym) && !self.is_own(this) { self.say("foreign-impl", format!("`{trait_}` can only be implemented for a struct or enum of this file")) }
        self.is_by_name(sym, &is, s)?;
        // What copies, compares or prints a value looks only at its type.
        let lives = instance::lifetimes_named(self.tt.sigs, is_std(sym), &s.around.this);
        let special = instance::is_for_some(&lives) || !s.around.gen_.outlives.is_empty() || !s.around.gen_.lasting.is_empty();
        if special && instance::known(is.of).is_some_and(|k| k != Known::Default) {
            return Err(Trouble::Report("unsupported", format!("`{trait_}` can only be implemented for all lifetimes that the type can have, as in `impl<'a> {trait_} for Name<'a>`"), None));
        }
        self.formed(|tt| tt.said_twice(&s.around.gen_.bounds).or_else(|| tt.ill_formed_bounds(&s.around.gen_.bounds)).or_else(|| is.args.iter().find_map(|t| tt.ill_formed(*t))));
        self.is_only_one(sym, &is, s);
        // What it must have.
        let mut names: Vec<&str> = t.methods.iter().filter(|m| !m.default && !s.methods.contains(&m.name)).map(|m| &*m.name).collect();
        names.extend(t.assoc.iter().filter(|a| !s.assoc.iter().any(|b| a.name == b.0)).map(|a| &*a.name));
        if !names.is_empty() { self.say("missing-item", format!("this lacks {} of the trait `{trait_}`", names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", "))) }
        // Without all of its types, what is asked of the `impl` leads back to it.
        let lacks = t.assoc.iter().any(|a| !s.assoc.iter().any(|b| a.name == b.0));
        for (name, _) in &s.assoc { if !t.assoc.iter().any(|a| a.name == *name) { self.say("not-in-trait", format!("the trait `{trait_}` has no type `{name}`")) } }
        // Its bounds, and those of the trait, whose first only says that it is the trait.
        for (s, assoc) in self.tt.asked_for_by(&is) {
            self.must(s.clone(), vec![], format_args!("which `{trait_}` asks for"));
            if assoc.is_empty() || !self.wrong.is_empty() { continue }
            let names = assoc.iter().map(|a| format!("`{}`", a.0)).collect::<Vec<_>>().join(", ");
            if let Answer::No = self.tt.satisfy(&Want { is: s, assoc, at: self.at, by: None, open: None }, 0) { self.say("type-mismatch", format!("`{trait_}` asks for another {names} than this has")) }
            self.tt.wants.clear();
        }
        let more: Vec<Want> = self.tt.inside(is.of, is.args.clone(), |tt| {
            let mut all = vec![];
            for b in &t.around.gen_.bounds[1..] {
                let of = tt.resolve_unsized(&b.ty)?;
                let (is, assoc) = tt.trait_ref(of, &b.of)?;
                all.push(Want { is, assoc, at: (0, 0), by: None, open: None });
            }
            Ok(all)
        })?;
        for w in more { self.must(w.is, w.assoc, format_args!("which `{trait_}` asks for")) }
        for (name, ty) in &s.assoc {
            let Some(a) = t.assoc.iter().find(|a| a.name == *name) else { continue };
            let of = if a.loose { self.tt.resolve_unsized(ty)? } else { self.tt.resolve(ty, "", At::Field)? };
            self.formed(|tt| tt.ill_formed(of));
            let wants: Result<Vec<_>, Trouble> = self.tt.inside(is.of, is.args.clone(), |tt| a.bounds.iter().map(|b| tt.trait_ref(of, b)).collect());
            for (w, assoc) in wants? { self.must(w, assoc, format_args!("which `{trait_}` asks for of `{name}`")) }
        }
        // rustc gives up where a method is looked for, but not where a field is.
        if trait_ == "Deref" && is_std(is.of) && !is_std(sym) && self.tt.own_target(this).is_some() && self.tt.custom_target(this).is_none() {
            self.say("unsupported", "what this leads to has a `Deref` itself, and so on without an end".into());
        }
        if instance::known(is.of) == Some(Known::Copy) && !is_std(sym) { self.fields_copy(this) }
        let asks = !t.supers.is_empty() || t.around.gen_.bounds.len() > 1 || !t.around.gen_.outlives.is_empty() || !t.around.gen_.lasting.is_empty() || !s.assoc.is_empty() || self.tt.block_demands(&s.around) || s.of.args.iter().any(|t| self.tt.is_bounded(t));
        let has = !s.around.gen_.lives.is_empty() || !s.around.gen_.types.is_empty() || s.of.parts().chain([&s.around.this]).chain(s.assoc.iter().map(|a| &a.1)).any(|t| !t.lifetimes().is_empty());
        if asks && has && !is_std(sym) && self.wrong.is_empty() && !self.tt.blocked && let Err((code, m)) = flow::formed(self.tt, sym, flow::Header::Impl(s), self.at) { self.say(code, m) }
        if instance::known(is.of) == Some(Known::Drop) && !is_std(sym) { self.for_all_values(sym, this, s)? }
        let std = if is_std(sym) { "::" } else { "" };
        for m in &s.methods {
            if is_std(is.of) && trait_ == "Hash" && &**m == "hash_slice" {
                self.say("unsupported", "a custom `Hash::hash_slice` is not supported; leave it out to hash each element with `hash`".into());
                continue;
            }
            let Some(of) = t.methods.iter().find(|o| o.name == *m) else {
                self.say("not-in-trait", format!("the trait `{trait_}` has no function `{m}`; put it in an `impl` block of its own, without a trait"));
                continue;
            };
            let Some((own, Sig::Fn(here))) = self.tt.sigs.look(&format!("{std}{}::{m}", self.tt.sigs.name(sym)), false) else { continue };
            if here.is_constant() != of.sig.is_constant() {
                let what = |f: &FnSig| if f.is_constant() { "a constant" } else { "a function" };
                self.say("not-in-trait", format!("`{m}` is {} in the trait `{trait_}`, so it cannot be {} here", what(&of.sig), what(here)));
                continue;
            }
            // Operators and the library take the function that must be written, never these.
            if is_std(is.of) && !is_std(sym) && of.default {
                let instead = match trait_ {
                    "Ord" => "it always follows `cmp`",
                    "Iterator" | "DoubleEndedIterator" if &**m != "size_hint" => "the library does not always use it",
                    "Hash" => "it always follows `hash`",
                    _ => "",
                };
                if !instead.is_empty() { self.say("unsupported", format!("a `{m}` of your own for `{trait_}` is not supported; leave it out, because {instead}")) }
            }
            let Some((there, _)) = self.tt.sigs.look(&format!("{}{trait_}::{m}", if is_std(is.of) { "::" } else { "" }), false) else { continue };
            if !lacks { self.agree(m, s, (own, here), (there, &of.sig), &is, t) }
        }
        Ok(())
    }
    /// Require a trait.
    fn must(&mut self, is: Trait, assoc: Vec<(Box<str>, Tv)>, why: std::fmt::Arguments) {
        let want = Want { is, assoc, at: self.at, by: None, open: None };
        if let Answer::No = self.tt.satisfy(&want, 0) {
            let m = format!("{}, {why}", self.tt.lacks(&want.is));
            self.say("missing-trait", m);
        }
        self.tt.wants.clear();
    }
    /// An `impl Drop` is for a struct or enum of this file, and for every value of it: when one goes away,
    /// nobody asks what is in it.
    fn for_all_values(&mut self, sym: SymId, this: Tv, s: &'s ImplSig) -> Result<(), Trouble> {
        let shown = |s: &Self| s.tt.show(&s.tt.vars, this);
        let Some(of) = self.tt.as_struct(this).filter(|_| self.is_own(this) && !self.tt.is_object(this)) else {
            self.say("bad-drop", format!("only a struct or enum can have a `drop` of its own, not `{}`", shown(self)));
            return Ok(());
        };
        let (of, args) = (of.sym, of.args.clone());
        // What is not for tests goes away without it, and nobody names a `drop`, so nobody could be told.
        if self.tt.sigs.is_testing(sym) && !self.tt.sigs.is_testing(of) { self.say("unsupported", "a `drop` only for tests is not supported for a type that is not only for them".into()) }
        if self.tt.is_copy(&self.tt.vars, this) { self.say("bad-drop", format!("`{}` is `Copy`, so it cannot have a `drop` of its own: that of a copy would run too", shown(self))) }
        if args.iter().enumerate().any(|(i, a)| !is_param(*a) || args[..i].contains(a)) {
            self.say("bad-drop", format!("this is only for some values of this type, `{}`; a `drop` must be for all of them", shown(self)));
            return Ok(());
        }
        // What the type says of its parameters is all that can be asked for.
        let (g, around) = (&s.around.gen_, self.tt.frame.env.clone());
        let theirs = self.tt.generics_of(of);
        let new: Vec<Tv> = (0..around.len()).map(|i| {
            let at = args.iter().position(|a| *a == around[i]);
            let loose = theirs.zip(at).is_some_and(|(t, at)| t.is_loose(at));
            self.tt.params.push(Param { name: g.types[i].to_string(), number: NO_NUMBER, known: 0, of: None, hidden: None, lives: 0, number_type: g.type_of(i), loose, bulk: Bulk::ONE });
            PARAM + self.tt.params.len() as u32 - 1
        }).collect();
        let there = args.iter().map(|a| around.iter().position(|b| a == b).map_or(ERR, |i| new[i])).collect();
        self.tt.inside(of, there, |tt| -> Result<(), Trouble> {
            for b in theirs.iter().flat_map(|t| &t.bounds) { let this = tt.resolve_unsized(&b.ty)?; let (is, assoc) = tt.trait_ref(this, &b.of)?; tt.promise(is, assoc)? }
            Ok(())
        })?;
        let asks: Vec<(Trait, Vec<(Box<str>, Tv)>)> = self.tt.inside(sym, new.clone(), |tt| g.bounds.iter().map(|b| { let this = tt.resolve_unsized(&b.ty)?; tt.trait_ref(this, &b.of) }).collect::<Result<_, Trouble>>())?;
        let less = (0..new.len()).any(|i| self.tt.param(new[i]).loose && !g.is_loose(i));
        let missing = asks.into_iter().any(|(is, assoc)| !matches!(self.tt.satisfy(&Want { is, assoc, at: self.at, by: None, open: None }, 0), Answer::Yes(_)));
        self.tt.wants.clear();
        if less || missing { self.say("bad-drop", format!("this asks for more than `{}` itself does; write the same bounds at both", shown(self))) }
        Ok(())
    }
    /// Only a struct or enum of this file can be `Copy` by an `impl`, and all in it is so too. A `Box` of one frees what it leads to.
    fn fields_copy(&mut self, this: Tv) {
        let Some(s) = self.tt.as_struct(this).filter(|_| self.is_own(this) && !self.tt.is_object(this)) else {
            return self.say("not-copy", format!("only a struct or enum can be `Copy` by an `impl`, not `{}`", self.tt.show(&self.tt.vars, this)));
        };
        if let Some(f) = self.tt.fields_of(s).iter().find(|f| !self.tt.is_copy(&self.tt.vars, f.ty)) {
            let m = format!("`{}` cannot be `Copy`, because it has a `{}`", self.tt.show(&self.tt.vars, this), self.tt.show(&self.tt.vars, f.ty));
            self.say("not-copy", m);
        }
    }

    /// What the language does by itself with values it does by the name of their type. If that of an `impl` follows from
    /// another one, as in `<X as Trait>::Name`, nobody would find it, and Rust itself forbids it for `Drop` and `Copy`.
    fn is_by_name(&mut self, sym: SymId, is: &Trait, s: &ImplSig) -> Result<(), Trouble> {
        let Some(k) = instance::known(is.of).filter(|_| !is_std(sym)) else { return Ok(()) };
        let head = matches!(*instance::expand_alias(self.tt.sigs, false, &s.around.this), Type::Assoc(_));
        let itself = |(a, t): (&Type, &Tv)| self.tt.same(*t, is.args[0]) && follows(self.tt.sigs, a, 0);
        if !head && !follows(self.tt.sigs, &s.around.this, 0) && !s.of.args.iter().zip(&is.args[1..]).any(itself) { return Ok(()) }
        let (trait_, shown) = (Known::NAMES[k as usize], self.tt.show(&self.tt.vars, is.args[0]));
        Err(match k {
            Known::Drop if head => Trouble::Report("bad-drop", format!("only a struct or enum can have a `drop` of its own, and this names one only by what an associated type stands for; write `{shown}` itself"), None),
            Known::Copy if head => Trouble::Report("not-copy", format!("only a struct or enum can be `Copy` by an `impl`, and this names one only by what an associated type stands for; write `{shown}` itself"), None),
            _ => Trouble::Report("unsupported", format!("an `impl` of `{trait_}` for what an associated type stands for is not supported; write the type itself, here `{shown}`"), None),
        })
    }
    /// Either the trait or the type must be of this file, so that no two files can say it.
    fn may_implement(&mut self, is: &Trait) -> Result<(), Trouble> {
        if !is_std(is.of) || self.tt.frame.std { return Ok(()) }
        for a in &is.args {
            let mut t = self.tt.find(*a);
            loop {
                if let Some(d) = self.tt.get(t).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)) { t = self.tt.find(d.elem) }
                else if let Some(b) = self.tt.boxed(t) { t = b }
                else { break }
            }
            if self.is_own(t) { return Ok(()) }
            if is_param(t) {
                let m = format!("`{}` is a trait of the library, so this must be for a type of this file, not for any `{}`", self.tt.sigs.name(is.of), self.tt.show(&self.tt.vars, t));
                return Err(Trouble::Report("foreign-impl", m, None));
            }
        }
        let shown = self.tt.show(&self.tt.vars, is.args[0]);
        let m = format!("both `{}` and `{shown}` are of the library, so this file cannot say how; put the value in a struct, as in `struct Name({shown});`", self.tt.sigs.name(is.of));
        Err(Trouble::Report("foreign-impl", m, None))
    }
    /// Is it a struct or enum of this file?
    fn is_own(&self, t: Tv) -> bool { self.tt.as_struct(t).is_some_and(|s| !is_std(s.sym) && s.closure.is_none()) }

    /// No other implementation may be for a type that this one is for.
    fn is_only_one(&mut self, sym: SymId, is: &Trait, s: &'s ImplSig) {
        // Nearly all are the only one, so nothing is written for them.
        let clash = |s: &Self| format!("`{}` is implemented for `{}` already", s.tt.show_trait(is), s.tt.show(&s.tt.vars, is.args[0]));
        // Every reference has a `Deref`, which is part of the language here.
        let leads = self.tt.is_ref(is.args[0]) && instance::std_item("Deref").is_some_and(|d| d.0 == is.of);
        if leads || self.tt.object_traits(is.args[0]).iter().any(|t| t.of == is.of) { return self.say("conflicting-impls", clash(self)) }
        if let Some(k) = instance::known(is.of) {
            if self.tt.attempt(|tt| overlaps_derive(tt, sym, s, k)) {
                return self.say("conflicting-impls", format!("{}, by `#[derive({})]`", clash(self), self.tt.show_trait(is)));
            }
            if self.tt.attempt(|tt| overlaps_ref_blanket(tt, sym, s, k)) {
                return self.say("conflicting-impls", clash(self));
            }
        }
        let others: Vec<SymId> = self.tt.sigs.impls_for(is.of, true, self.tt.only_owner(is), self.tt.heads(&is.args))
            .filter(|o| *o != sym && (is_std(*o) || self.tt.sigs.order(*o) < self.tt.sigs.order(sym)))
            .collect();
        let calls = self.tt.sigs.impls_by_call();
        for o in others {
            let Some(other) = self.tt.impl_sig(o) else { continue };
            if self.tt.attempt(|tt| overlap(tt, (sym, s), (o, other))) {
                let mut n = String::new();
                other.around.this.write_named(&mut n, &other.around.gen_.types);
                let m = format!("{}, by `impl {} for {n}`", clash(self), self.tt.sigs.name(is.of));
                return self.say("conflicting-impls", m);
            }
            // Those that differ only in this are one type when code is made.
            if !calls.is_empty() && [sym, o].iter().any(|i| calls.contains(i)) && self.tt.attempt(|tt| { tt.in_copy = true; let both = overlap(tt, (sym, s), (o, other)); tt.in_copy = false; both }) {
                return self.say("unsupported", format!("`{}` for `{}` and another `impl` for function types that differ only in their lifetimes is not supported; wrap one of them in a struct", self.tt.show_trait(is), self.tt.show(&self.tt.vars, is.args[0])));
            }
        }
    }

    /// Can the function `own` of an `impl` be called as the one of the trait?
    fn agree(&mut self, name: &str, s: &'s ImplSig, own: (SymId, &'s FnSig), there: (SymId, &'s FnSig), is: &Trait, t: &TraitSig) {
        let ((sym, f), (of, w)) = (own, there);
        let mut say = |m: String| self.wrong.push(("wrong-signature", m));
        if f.has_self != w.has_self {
            return say(if f.has_self { format!("`{name}` has no `self` in the trait, so it cannot have one here") } else { format!("`{name}` has `{}` in the trait, so it must have it here too", match w.params[0] { Type::Ref(..) => "&self", Type::RefMut(..) => "&mut self", _ => "self" }) });
        }
        if f.params.len() != w.params.len() { return say(format!("`{name}` has {} parameters here, but {} in the trait", f.params.len(), w.params.len())) }
        let none = Generics::default();
        let (g, h) = (f.generics.as_deref().unwrap_or(&none), w.generics.as_deref().unwrap_or(&none));
        let (a, b) = (s.around.gen_.types.len(), t.around.gen_.types.len());
        let (mine, theirs) = (g.types.get(a..).unwrap_or(&[]), h.types.get(b..).unwrap_or(&[]));
        if mine.len() != theirs.len() || mine.iter().zip(theirs).any(|(m, t)| m.is_empty() != t.is_empty()) {
            return say(format!("`{name}` has {} type parameters here, but {} in the trait; write them as they are there", mine.len(), theirs.len()));
        }
        if h.opaque.is_empty() && !g.opaque.is_empty() { return self.say("wrong-signature", format!("`{name}` gives an `impl Trait` here, but not in the trait")) }
        if !h.opaque.is_empty() && (g.opaque.len() > 1 || !g.opaque.is_empty() && f.ret != Type::Opaque(0)) { return self.say("unsupported", format!("`impl Trait` as a part of the result of `{name}` is not supported in a trait")) }
        let around = self.tt.frame.env.clone();
        let numbers = |g: &Generics, from: usize| -> Vec<(usize, Prim)> { g.numbers.iter().filter(|n| n.0 as usize >= from).map(|n| (n.0 as usize - from, n.1)).collect() };
        if (0..mine.len()).any(|i| h.is_loose(b + i) && !g.is_loose(a + i)) { return say(format!("the trait lets a type parameter of `{name}` have no size; write `?Sized` here too")) }
        if numbers(g, a) != numbers(h, b) { return say(format!("the type parameters of `{name}` are not the same as in the trait")) }
        let own: Vec<Tv> = mine.iter().enumerate().map(|(i, n)| { self.tt.params.push(Param { name: if n.is_empty() { "impl Trait".into() } else { n.to_string() }, number: NO_NUMBER, known: 0, of: None, hidden: None, lives: 0, number_type: g.type_of(a + i), loose: h.is_loose(b + i), bulk: Bulk::ONE }); PARAM + self.tt.params.len() as u32 - 1 }).collect();
        let (mine_in, there_in) = ([&around[..], &own].concat(), [&is.args[..], &own].concat());
        // What the trait says of its parameters is what can be relied on.
        let types = |tt: &mut Types<'s>, f: &FnSig| -> Result<Vec<Tv>, Trouble> { f.params.iter().chain([&f.ret]).map(|t| tt.resolve(t, "", At::Fn)).collect() };
        let bounds = h.bounds.get(t.around.gen_.bounds.len()..).unwrap_or(&[]);
        let wanted = self.tt.inside(of, there_in.clone(), |tt| {
            for b in bounds { let this = tt.resolve_unsized(&b.ty)?; let (is, assoc) = tt.trait_ref(this, &b.of)?; tt.promise(is, assoc)? }
            types(tt, w)
        });
        let asked = g.bounds.get(s.around.gen_.bounds.len()..).unwrap_or(&[]);
        let found = self.tt.inside(sym, mine_in.clone(), |tt| {
            let asks: Result<Vec<_>, Trouble> = asked.iter().map(|b| { let this = tt.resolve_unsized(&b.ty)?; tt.trait_ref(this, &b.of) }).collect();
            Ok::<_, Trouble>((asks?, types(tt, f)?))
        });
        // What is wrong with a type is told where it is written.
        if wanted.is_err() && found.is_ok() && f.has_self && self.tt.is_unsized(self.tt.find(is.args[0])) {
            return self.say("wrong-signature", format!("`{name}` does not fit the trait, which passes a value there that has no fixed size"));
        }
        let (Ok(wanted), Ok((asks, found))) = (wanted, found) else { self.tt.blocked = true; return };
        for (is, assoc) in asks {
            let want = Want { is, assoc, at: self.at, by: None, open: None };
            if !matches!(self.tt.satisfy(&want, 0), Answer::Yes(_)) {
                let m = format!("`{name}` asks for `{}: {}` here, but not in the trait", self.tt.show(&self.tt.vars, want.is.args[0]), self.tt.show_trait(&want.is));
                self.say("wrong-signature", m);
            }
        }
        for (i, (a, b)) in found.iter().zip(&wanted).enumerate() {
            if i == f.params.len() && !h.opaque.is_empty() { if !self.hides_alike(name, (f, g), h, (of, &there_in), *a) { return } continue }
            if self.tt.same(*a, *b) { continue }
            // Then only the lifetimes that a function in it declares are others.
            if self.tt.show(&self.tt.vars, *a) == self.tt.show(&self.tt.vars, *b) { return self.unclear(name) }
            let what = if i == f.params.len() { "gives".to_string() } else if i == 0 && f.has_self { "has `self` as".into() } else { format!("takes, as number {},", i + 1 - f.has_self as usize) };
            let m = format!("`{name}` {what} `{}` here, but `{}` in the trait", self.tt.show(&self.tt.vars, *a), self.tt.show(&self.tt.vars, *b));
            return self.say("wrong-signature", m);
        }
        let (x, y) = (early(f, g, &s.around.gen_), early(w, h, &t.around.gen_));
        let lives: Vec<(usize, usize)> = x.iter().copied().zip(y.iter().copied()).collect();
        if x.len() != lives.len() || y.len() != lives.len() { return self.say("wrong-signature", format!("the lifetimes of `{name}` are not those that it has in the trait; write them as they are there")) }
        match crate::flow::asks_more(self.tt, sym, &crate::flow::Method { s, f, of, w, is, here: &mine_in, there: &there_in, lives: lives.clone() }) {
            Ok(None) => {}
            Ok(Some(what)) => return self.say("wrong-signature", format!("`{name}` asks for `{what}` here, which does not follow from what the trait says")),
            Err(m) => return self.say("unsupported", m),
        }
        self.lives_agree(name, s, f, (w, h), is.of, t, &lives);
    }

    /// Has what the function `f` gives, which is `t`, all that the trait says of what its own one hides?
    fn hides_alike(&mut self, name: &str, (f, g): (&FnSig, &Generics), h: &Generics, (of, env): (SymId, &[Tv]), t: Tv) -> bool {
        let said = |b: &crate::TraitRef| if b.is_call() { b.parts().all(|t| t.lifetimes().is_empty()) } else { true };
        let quiet = |b: &crate::written::Bound| b.ty.lifetimes().is_empty() && b.of.is_quiet();
        let from = h.around.as_ref().map_or(0, |a| a.gen_.bounds.len());
        // Who calls it with a known type calls the one of the `impl`, so that must not ask for less.
        let own = |g: &Generics| g.lasting.iter().filter(|l| !matches!(l.0, Type::Opaque(_))).count() + g.outlives.len();
        let around = |g: &Generics| g.around.as_ref().map_or(0, |a| own(&a.gen_));
        // `Self: Sized` need not stand in the `impl`.
        let asked = |tt: &Types, g: &Generics, from: usize| g.bounds.iter().skip(from).filter(|b| !tt.look_trait(&b.of.name, false).is_some_and(instance::is_sized)).count();
        let plain = h.bounds.iter().skip(from).all(quiet) && own(h) == around(h) && own(g) == around(g)
            && asked(self.tt, h, from) == asked(self.tt, g, g.around.as_ref().map_or(0, |a| a.gen_.bounds.len()))
            && h.opaque[0].iter().chain(g.opaque.iter().flatten()).all(said);
        let look = |tt: &Types, b: &crate::TraitRef| tt.look_trait(&b.name, false);
        let fine = plain && if g.opaque.is_empty() {
            // Nothing here looks at what the lifetimes in it do.
            let mut open = !f.ret.lifetimes().is_empty();
            let std = h.opaque[0].iter().all(|b| look(self.tt, b).is_some_and(is_std));
            f.ret.walk(&mut |t| open |= matches!(t, Type::Param(_) | Type::Assoc(_)) && !std);
            !open
        } else {
            h.opaque[0].iter().all(|b| {
                let Some(b) = look(self.tt, b) else { return false };
                g.opaque[0].iter().any(|a| look(self.tt, a).is_some_and(|a| self.tt.asked_for(a).contains(&b)))
            })
        };
        if !fine {
            self.say("unsupported", format!("what `{name}` gives here is not written as in the trait; write the same `impl Trait` in both"));
            return false;
        }
        let wants = self.tt.inside(of, env.to_vec(), |tt| h.opaque[0].iter().map(|b| tt.trait_ref(t, b)).collect::<Result<Vec<_>, _>>());
        let Ok(wants) = wants else { self.tt.blocked = true; return false };
        for (is, assoc) in wants {
            let want = Want { is, assoc, at: self.at, by: None, open: None };
            if !matches!(self.tt.satisfy(&want, 0), Answer::Yes(_)) {
                let m = format!("`{name}` gives `{}` here, which is not the `{}` that the trait says", self.tt.show(&self.tt.vars, t), self.tt.show_trait(&want.is));
                self.say("wrong-signature", m);
                return false;
            }
        }
        
        true
    }

    /// Do the lifetimes allow all that the trait does?
    fn lives_agree(&mut self, name: &str, s: &ImplSig, f: &FnSig, (w, h): (&FnSig, &Generics), of: SymId, t: &TraitSig, own: &[(usize, usize)]) {
        let (a, b) = (&s.around.gen_, &t.around.gen_);
        let mut here = View { sig: s, in_trait: false, lives: a.lives.len(), types: a.types.len(), std: self.tt.frame.std, last: HERE, behind: vec![], exact: false, alias: None };
        let mut there = View { sig: s, in_trait: true, lives: b.lives.len(), types: b.types.len(), std: is_std(of), last: HERE, behind: vec![], exact: false, alias: None };
        // For each lifetime of the function here, those that it is given for one of the trait.
        let mut given: Vec<(Life, Life, bool)> = vec![];
        let mut known: Vec<(Life, Life)> = a.outlives.iter().map(|o| (o.0 as Life, o.1 as Life)).chain(h.outlives.iter().map(|o| (there.life(o.0), there.life(o.1)))).collect();
        given.extend(own.iter().map(|(i, k)| (here.life(FIRST + (a.lives.len() + i) as Lt), there.life(FIRST + (b.lives.len() + k) as Lt), true)));
        let mut pairs = vec![];
        let mut first: [Option<Life>; 2] = [None; 2];
        let source = [self.tt.elided(f).ok(), self.tt.elided(w).ok()];
        for (i, (p, q)) in f.params.iter().zip(&w.params).enumerate() {
            let (mut x, mut y) = (vec![], vec![]);
            self.lives(p, &mut here, None, &mut x);
            self.lives(q, &mut there, None, &mut y);
            for (k, all) in [&x, &y].into_iter().enumerate() { if source[k].is_some_and(|s| s.0 == i) { first[k] = all.first().map(|l| l.0) } }
            if x.len() != y.len() { return self.unclear(name) }
            pairs.extend(x.into_iter().zip(y));
        }
        known.append(&mut there.behind);
        // All that follows from what is known.
        while let Some(new) = known.iter().flat_map(|a| known.iter().filter(|b| b.0 == a.1).map(|b| (a.0, b.1))).find(|n| !known.contains(n)) { known.push(new) }
        let longer = |a: Life, b: Life| a == b || a == STATIC as Life || known.contains(&(a, STATIC as Life)) || known.contains(&(a, b));
        // Many types that are taken to need just the same are not that strict in Rust.
        let (mut fine, mut same) = (true, true);
        let strict = h.opaque.is_empty() || pairs.iter().all(|((x, _), (y, _))| *x >= OWN || longer(*x, *y) && longer(*y, *x));
        for ((x, exact), (y, _)) in pairs { if x >= OWN { given.push((x, y, exact)) } else { fine &= longer(y, x); same &= !exact || longer(x, y) } }
        // One that must be just that of the trait cannot be another too.
        for g in given.iter().filter(|g| g.2) { fine &= given.iter().all(|o| o.0 != g.0 || longer(o.1, g.1)) }
        let (mut x, mut y) = (vec![], vec![]);
        self.lives(&f.ret, &mut here, first[0], &mut x);
        self.lives(&w.ret, &mut there, first[1], &mut y);
        if !h.opaque.is_empty() {
            // The `impl` may say how long it lasts where the trait does not.
            let lasts = h.lasting.iter().any(|l| matches!(l.0, Type::Opaque(_)));
            // All else must be the same in both, as those who know the type see only what the `impl` says.
            if let Some(g) = f.generics.as_ref().filter(|g| !g.opaque.is_empty()) { self.hidden_lives(g, lasts, &mut here, first[0], &mut x) }
            self.hidden_lives(h, lasts, &mut there, first[1], &mut y);
            for l in x.iter_mut().chain(&mut y) { l.1 = true }
            let once = |l: &(Life, Life, bool)| given.iter().all(|o| (o.0 == l.0) == (o.1 == l.1));
            if !strict || !given.iter().all(once) { return self.unclear(name) }
        }
        if x.len() != y.len() { return self.unclear(name) }
        for ((x, exact), (y, _)) in x.into_iter().zip(y) {
            if x < OWN { fine &= longer(x, y); same &= !exact || longer(y, x) } else {
                let mut from = given.iter().filter(|g| g.0 == x).peekable();
                fine &= from.peek().is_some() && from.all(|g| longer(g.1, y) && (!exact || !g.2 || longer(y, g.1)));
            }
        }
        if !fine { self.say("wrong-signature", format!("the lifetimes of `{name}` are not those that it has in the trait; write them as they are there")) } else if !same { self.unclear(name) }
    }
    /// The lifetimes in what is said of the type that a function hides.
    fn hidden_lives(&self, g: &Generics, lasts: bool, v: &mut View, anon: Option<Life>, out: &mut Vec<(Life, bool)>) {
        let life = |v: &mut View, l: Lt| if l != ANON { v.life(l) } else { anon.unwrap_or(STATIC as Life) };
        for (_, l) in g.lasting.iter().filter(|l| lasts && matches!(l.0, Type::Opaque(_))) { let l = life(v, *l); out.push((l, true)) }
        for b in g.opaque.iter().flatten() {
            for l in &b.lives { let l = life(v, *l); out.push((l, true)) }
            for t in b.parts() { self.lives(t, v, anon, out) }
        }
    }
    fn unclear(&mut self, name: &str) { self.say("unsupported", format!("the lifetimes in the types of `{name}` are too involved; write the types as they are in the trait")) }

    /// The lifetimes in a type, in their order, and whether it must be just this one. `anon`: what
    /// one that is not written is.
    fn lives(&self, t: &Type, v: &mut View, anon: Option<Life>, out: &mut Vec<(Life, bool)>) {
        let life = |v: &mut View, l: Lt| if l != ANON { v.life(l) } else { anon.unwrap_or_else(|| { v.last += 1; v.last }) };
        // What stands in the header of the `impl`.
        let header = |f: &Self, v: &View, t: &Type, out: &mut Vec<(Life, bool)>| f.lives(t, &mut View { sig: v.sig, in_trait: false, lives: v.sig.around.gen_.lives.len(), types: 0, std: f.tt.frame.std, last: HERE, behind: vec![], exact: v.exact, alias: None }, None, out);
        let all = |f: &Self, v: &mut View, parts: &mut dyn Iterator<Item = &Type>, out: &mut Vec<(Life, bool)>| {
            let outer = std::mem::replace(&mut v.exact, true);
            for p in parts { f.lives(p, v, anon, out) }
            v.exact = outer;
        };
        let of_trait = |f: &Self, v: &mut View, of: &crate::TraitRef, out: &mut Vec<(Life, bool)>| for l in f.tt.lives_of_trait(of) { let l = life(v, l); out.push((l, true)) };
        let ty = t;
        let (name, given, args) = match t { Type::Named(n) => (&**n, &[][..], &[][..]), Type::Of(o) => (&*o.name, &o.lives[..], &o.args[..]), _ => ("", &[][..], &[][..]) };
        if !name.is_empty() && let Some((sym, Sig::Alias(a))) = self.tt.sigs.look(name, v.std) {
            let lives: Vec<Life> = (0..a.generics.as_ref().map_or(0, |g| g.lives.len())).map(|i| life(v, given.get(i).copied().unwrap_or(ANON))).collect();
            let types = args.iter().map(|a| { let mut all = vec![]; self.lives(a, v, anon, &mut all); all }).collect();
            let mut inner = View { sig: v.sig, in_trait: v.in_trait, lives: 0, types: 0, std: is_std(sym), last: v.last, behind: vec![], exact: v.exact, alias: Some((lives, types)) };
            self.lives(&a.ty, &mut inner, None, out);
            v.last = inner.last;
            return v.behind.append(&mut inner.behind);
        }
        match t {
            Type::Param(i) if let Some(a) = &v.alias => out.extend(a.1.get(*i as usize).into_iter().flatten().map(|l| (l.0, l.1 || v.exact))),
            Type::Ref(l, t) | Type::RefMut(l, t) => {
                let (l, from) = (life(v, *l), out.len());
                out.push((l, v.exact));
                match &**t {
                    Type::Dyn(of) if of.1 == LINK => { out.push((l, v.exact)); of_trait(self, v, &of.0, out); all(self, v, &mut of.0.parts(), out) }
                    t if matches!(ty, Type::RefMut(..)) => all(self, v, &mut [t].into_iter(), out),
                    t => self.lives(t, v, anon, out),
                }
                v.behind.extend(out[from + 1..].iter().map(|x| (x.0, l)));
            }
            Type::Dyn(of) => {
                let l = if of.1 == LINK { STATIC as Life } else { life(v, of.1) };
                out.push((l, v.exact));
                of_trait(self, v, &of.0, out);
                if !of.0.is_call() { return all(self, v, &mut of.0.parts(), out) }
                for l in of.0.parts().flat_map(Type::lifetimes).filter(|l| *l < BOUND) { let l = life(v, l); out.push((l, true)) }
            }
            Type::Pointer(_) => for l in t.lifetimes().into_iter().filter(|l| *l < BOUND) { let l = life(v, l); out.push((l, true)) },
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.lives(t, v, anon, out),
            Type::Array(a) => self.lives(&a.0, v, anon, out),
            Type::Tuple(parts) => for p in parts { self.lives(p, v, anon, out) },
            Type::Result(both) => { self.lives(&both.0, v, anon, out); self.lives(&both.1, v, anon, out) }
            Type::Of(of) if self.tt.sigs.look(&of.name, v.std).is_some_and(|l| instance::is_box(l.0)) => self.lives(&of.args[0], v, anon, out),
            // How a type uses its lifetimes and types is not looked at here.
            Type::Named(name) => for _ in 0..self.lives_of(name, v.std) { let l = life(v, ANON); out.push((l, true)) },
            Type::Of(of) => {
                if of.lives.is_empty() { for _ in 0..self.lives_of(&of.name, v.std) { let l = life(v, ANON); out.push((l, true)) } }
                for l in &of.lives { let l = life(v, *l); out.push((l, true)) }
                all(self, v, &mut of.args.iter(), out)
            }
            Type::Param(i) if v.in_trait && (*i as usize) < v.types => header(self, v, if *i == 0 { &v.sig.around.this } else { v.sig.of.args.get(*i as usize - 1).unwrap_or(&v.sig.around.this) }, out),
            // What the `impl` says of a type with lifetimes of its own, whose lifetimes stand here.
            Type::Assoc(a) if v.alias.is_none() && !v.sig.types.is_empty() && let Some(of) = &a.1 && crate::families::is_family(&of.name) && a.0 == (if v.in_trait { Type::Param(0) } else { v.sig.around.this.clone() }) && let Some((_, t)) = v.sig.types.iter().find(|n| n.0 == a.2) => {
                // Those of the trait come first.
                let from = self.tt.sigs.look(crate::families::of(&of.name), v.std).map_or(0, |t| if let Sig::Trait(t) = t.1 { t.around.gen_.lives.len() } else { 0 }).min(of.lives.len());
                let lives = (0..v.sig.around.gen_.lives.len()).map(|i| i as Life + FIRST as Life).chain(of.lives[from..].iter().map(|l| life(v, *l))).collect();
                let mut inner = View { sig: v.sig, in_trait: false, lives: 0, types: 0, std: false, last: v.last, behind: vec![], exact: v.exact, alias: Some((lives, vec![])) };
                self.lives(t, &mut inner, None, out);
                v.last = inner.last;
                v.behind.append(&mut inner.behind);
            }
            Type::Assoc(a) if v.alias.is_none() && a.0 == if v.in_trait { Type::Param(0) } else { v.sig.around.this.clone() } => if let Some((_, t)) = v.sig.assoc.iter().find(|n| n.0 == a.2) { header(self, v, t, out) },
            // It is the same if what it follows from is.
            Type::Assoc(a) => all(self, v, &mut [&a.0].into_iter().chain(a.1.iter().flat_map(|of| of.parts())), out),
            _ => {}
        }
    }
    fn lives_of(&self, name: &str, std: bool) -> usize {
        match self.tt.sigs.look(name, std) { Some((_, Sig::Struct(StructSig { generics: Some(g), .. }) | Sig::Alias(AliasSig { generics: Some(g), .. }))) => g.lives.len(), _ => 0 }
    }
}

/// Open an `impl` header with fresh unification variables for its type and const parameters.
fn open_impl<'s>(tt: &mut Types<'s>, sym: SymId, s: &'s ImplSig) -> Option<(Vec<Tv>, Trait)> {
    let env: Vec<Tv> = s.around.gen_.types.iter().map(|_| tt.new_var()).collect();
    let is = tt.inside(sym, env.clone(), |tt| {
        let this = tt.resolve_unsized(&s.around.this).ok()?;
        tt.trait_ref(this, &s.of).ok().map(|r| r.0)
    })?;
    Some((env, is))
}

/// Append the trait and implicit `Sized` bounds of an opened `impl` header. For `Fn(A) -> B` the result stands behind the arguments.
fn push_impl_bounds<'s>(tt: &mut Types<'s>, sym: SymId, s: &'s ImplSig, env: &[Tv], out: &mut Vec<Trait>) {
    let g = &s.around.gen_;
    for (i, &v) in env.iter().enumerate() {
        if !g.is_loose(i) && g.type_of(i).is_none() {
            out.push(Trait { of: instance::sized_sym(), args: vec![v] });
        }
    }
    for bound in &g.bounds {
        if let Ok(Ok((mut is, assoc))) = tt.inside(sym, env.to_vec(), |tt| tt.resolve_unsized(&bound.ty).map(|t| tt.trait_ref(t, &bound.of))) {
            if instance::calls(is.of).is_some() { is.args.extend(assoc.first().map(|a| a.1)) }
            out.push(is);
        }
    }
}

/// Does `t` have a local struct or enum at its fundamental head (behind `&`, `&mut`, `Box`)?
fn is_own_head(tt: &Types, mut t: Tv) -> bool {
    loop {
        t = tt.find(t);
        if let Some(d) = tt.get(t) && tt.is_ref(t) { t = d.elem }
        else if let Some(inner) = tt.boxed(t) { t = inner }
        else { return tt.as_struct(t).is_some_and(|s| !is_std(s.sym)) }
    }
}

/// Unwrap one `&`/`&mut` layer (including `&str`), or unify an open variable with `&?`.
fn strip_ref(tt: &mut Types, t: Tv) -> Option<Tv> {
    let t = tt.find(t);
    if let Some(d) = tt.get(t) {
        match d.kind {
            Kind::Ref | Kind::RefMut => return Some(tt.find(d.elem)),
            Kind::RefStr => return Some(STR),
            _ => {}
        }
    }
    if is_var(t) {
        let inner = tt.new_var();
        let r = tt.def(Kind::Ref, inner, 0);
        if tt.unify(t, r) { return Some(inner) }
    }
    None
}

/// Does `impl` overlap with `#[derive(k)]` on its target struct/enum?
fn overlaps_derive<'s>(tt: &mut Types<'s>, sym: SymId, s: &'s ImplSig, k: Known) -> bool {
    let Some((env, is)) = open_impl(tt, sym, s) else { return false };
    let this = tt.find(is.args[0]);
    let derived = tt.as_struct(this).is_some_and(|st| {
        !st.object && st.closure.is_none()
            && matches!(tt.sigs.signature(st.sym), Some(Sig::Struct(StructSig { derives, .. })) if derives & k.bit() != 0)
    });
    if !derived { return false }
    if is.args.len() > 1 && !tt.unify(is.args[0], is.args[1]) { return false }
    let mut bounds = vec![];
    push_impl_bounds(tt, sym, s, &env, &mut bounds);
    bounds_can_hold(tt, &bounds, 0)
}

/// Does `impl` overlap with the library's blanket reference impls for known trait `k`?
fn overlaps_ref_blanket<'s>(tt: &mut Types<'s>, sym: SymId, s: &'s ImplSig, k: Known) -> bool {
    if matches!(k, Known::Default | Known::Drop) { return false }
    let Some((env, is)) = open_impl(tt, sym, s) else { return false };
    let this = tt.find(is.args[0]);
    if !tt.is_ref(this) && this != REF_STR { return false }
    // `&T` unconditionally implements `Copy`/`Clone`, and `&mut T` has `!Clone` / cannot be `Copy`.
    if matches!(k, Known::Copy | Known::Clone) { return true }
    let mut inner = Vec::with_capacity(is.args.len());
    for &a in &is.args {
        let Some(u) = strip_ref(tt, a) else { return false };
        inner.push(u);
    }
    let mut bounds = vec![];
    push_impl_bounds(tt, sym, s, &env, &mut bounds);
    bounds.push(Trait { of: is.of, args: inner });
    bounds_can_hold(tt, &bounds, 0)
}

/// Could another crate that uses this one implement it for a type of its own? Rust asks this of every program. A trait of
/// this file for `&X` is such a one, as `&` and `Box` count as the type in them, and `Tr<X> for u8` too, but not for `Vec<X>`.
fn is_for_others(tt: &Types, is: &Trait) -> bool {
    // What a call gives is nobody's choice.
    is.args.iter().take(if instance::calls(is.of).is_some() { 2 } else { usize::MAX }).any(|a| {
        let mut t = tt.find(*a);
        while let Some(to) = tt.get(t).filter(|d| matches!(d.kind, Kind::Ref | Kind::RefMut)).map(|d| d.elem).or_else(|| tt.boxed(t)) { t = tt.find(to) }
        is_var(t)
    })
}

/// Can what a call of `this` gives be what the bound `b`, a `Fn(A) -> B`, says?
fn gives(tt: &mut Types, this: Tv, b: &Trait) -> bool {
    if instance::calls(b.of).is_none() { return true }
    let (Some((_, has)), Some(ret)) = (tt.called_as(this), b.args.get(2)) else { return true };
    tt.unify(has, *ret)
}

/// Can all `bounds` hold simultaneously for some instantiation of open variables,
/// under Rust's open-world coherence rules?
fn bounds_can_hold<'s>(tt: &mut Types<'s>, bounds: &[Trait], depth: u32) -> bool {
    const MAX_DEPTH: u32 = 64;
    if bounds.is_empty() || tt.is_over() { return true }
    // To look for implementations takes much longer than to look at a type.
    if depth > MAX_DEPTH || tt.is_enough(1 << 10) { tt.goes_on(Over::Trait); return true }
    // Pick one of which it is known that nobody else can say that it holds.
    let pick = bounds.iter().position(|b| {
        if instance::is_sized(b.of) { return !is_var(tt.find(b.args[0])) }
        !is_for_others(tt, b) && (!is_std(b.of) || instance::calls(b.of).is_some() || b.args.iter().any(|&a| is_own_head(tt, a)))
    });
    let Some(idx) = pick else { return true };
    let b = &bounds[idx];
    let rest: Vec<Trait> = bounds.iter().enumerate().filter(|&(i, _)| i != idx).map(|(_, t)| t.clone()).collect();
    let this = tt.find(b.args[0]);
    if instance::is_sized(b.of) {
        return !tt.is_unsized(this) && bounds_can_hold(tt, &rest, depth);
    }
    // Auto traits of a trait object are fixed by its principal and markers.
    // For open types, a future implementation can still satisfy the bound.
    let marker = tt.auto_trait(b.of);
    if marker != 0 {
        return (!tt.is_object(this) || matches!(tt.auto_answer(this, marker), crate::traits::Answer::Yes(_)))
            && bounds_can_hold(tt, &rest, depth + 1)
    }
    if tt.is_object(this) && let Some(have) = tt.object_traits(this).into_iter().find(|t| t.of == b.of) {
        let ok = tt.attempt(|tt| {
            have.args.iter().zip(&b.args).all(|(x, y)| tt.unify(*x, *y)) && gives(tt, this, b) && bounds_can_hold(tt, &rest, depth + 1)
        });
        if ok { return true }
    }
    if let Some(kind) = instance::calls(b.of) {
        if let Some((to, least)) = tt.called_through(this, kind) {
            let next = [&rest[..], &[Trait { of: instance::calls_sym(least), args: [&[to], &b.args[1..]].concat() }]].concat();
            return bounds_can_hold(tt, &next, depth + 1);
        }
        // Nobody else can say it of a type, so only a pointer to a function is left.
        let Some((params, _)) = tt.called_as(this).filter(|_| tt.is_pointer(this)) else { return false };
        return tt.attempt(|tt| tt.unify(params, b.args[1]) && gives(tt, this, b) && bounds_can_hold(tt, &rest, depth + 1));
    }
    if let Some(k) = instance::known(b.of) {
        // Library blanket impls on `&T` / `&mut T`.
        if tt.is_ref(this) || this == REF_STR {
            if matches!(k, Known::Copy | Known::Clone) {
                if (tt.kind(this) == Some(Kind::Ref) || this == REF_STR) && bounds_can_hold(tt, &rest, depth + 1) { return true }
            } else if !matches!(k, Known::Default | Known::Drop) {
                let ok = tt.attempt(|tt| {
                    let mut inner = Vec::with_capacity(b.args.len());
                    for &a in &b.args { inner.push(strip_ref(tt, a)?); }
                    let mut next = rest.clone();
                    next.push(Trait { of: b.of, args: inner });
                    Some(bounds_can_hold(tt, &next, depth + 1))
                }).unwrap_or(false);
                if ok { return true }
            }
        }
        // `#[derive(k)]` on a struct or enum.
        if let Some(st) = tt.as_struct(this) && !st.object && st.closure.is_none()
            && matches!(tt.sigs.signature(st.sym), Some(Sig::Struct(StructSig { derives, .. })) if derives & k.bit() != 0)
        {
            let (st_sym, st_args) = (st.sym, st.args.clone());
            let ok = tt.attempt(|tt| {
                if b.args.len() > 1 && !tt.unify(b.args[0], b.args[1]) { return false }
                let mut next = rest.clone();
                let gen_ = tt.generics_of(st_sym);
                for (i, &a) in st_args.iter().enumerate() {
                    if gen_.is_none_or(|g| g.type_of(i).is_none()) {
                        let args = if b.args.len() == 2 { vec![a, a] } else { vec![a] };
                        next.push(Trait { of: b.of, args });
                    }
                }
                bounds_can_hold(tt, &next, depth + 1)
            });
            if ok { return true }
        }
    }
    // With those only for tests: `pon test` has them all at once.
    let impls: Vec<SymId> = tt.sigs.impls_for(b.of, true, tt.only_owner(b), tt.heads(&b.args)).collect();
    for imp in impls {
        let Some(sig) = tt.impl_sig(imp) else { continue };
        let ok = tt.attempt(|tt| {
            let Some((env, head)) = open_impl(tt, imp, sig) else { return false };
            if !head.args.iter().zip(&b.args).all(|(x, y)| tt.unify(*x, *y)) { return false }
            let mut next = rest.clone();
            push_impl_bounds(tt, imp, sig, &env, &mut next);
            bounds_can_hold(tt, &next, depth + 1)
        });
        if ok { return true }
    }
    false
}

/// Is there a type that both of these are for?
fn overlap<'s>(tt: &mut Types<'s>, a: (SymId, &'s ImplSig), b: (SymId, &'s ImplSig)) -> bool {
    let (Some((ea, ia)), Some((eb, ib))) = (open_impl(tt, a.0, a.1), open_impl(tt, b.0, b.1)) else { return false };
    if !ia.args.iter().zip(&ib.args).all(|(x, y)| tt.unify(*x, *y)) { return false }
    let mut bounds = vec![];
    push_impl_bounds(tt, a.0, a.1, &ea, &mut bounds);
    push_impl_bounds(tt, b.0, b.1, &eb, &mut bounds);
    bounds_can_hold(tt, &bounds, 0)
}

/// Is there `fn(A)` or `dyn Fn(A)` in what the header names?
pub(crate) fn by_call(s: &ImplSig, has: impl Fn(&Type) -> bool) -> bool { has(&s.around.this) || s.of.args.iter().any(has) }
fn is_call(t: &Type) -> bool { match t { Type::Pointer(_) => true, Type::Dyn(of) => of.0.is_call(), _ => false } }
pub(crate) fn has_call(t: &Type) -> bool { let mut any = false; t.walk(&mut |t| any |= is_call(t)); any }
pub(crate) fn names_call(sigs: &Sigs, t: &Type, depth: u32) -> bool { names(sigs, t, depth, &is_call) }
/// Is there an associated type in it, also by an alias?
fn follows(sigs: &Sigs, t: &Type, depth: u32) -> bool { names(sigs, t, depth, &|t| matches!(t, Type::Assoc(_))) }
fn names(sigs: &Sigs, t: &Type, depth: u32, is: &dyn Fn(&Type) -> bool) -> bool {
    let t = instance::expand_alias(sigs, false, t);
    let mut any = is(&t);
    // An alias without an end is reported where it stands.
    if depth < 100 { t.walk_if(&mut |part| std::ptr::eq(part, &*t) || { any = any || names(sigs, part, depth + 1, is); false }) }
    any
}
