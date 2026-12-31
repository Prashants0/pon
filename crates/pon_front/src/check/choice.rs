//! Tuples, enums, `Option` and `Result`: making them, and patterns that take them apart.
use super::*;
use crate::Form;
use std::sync::Arc;

/// A variant of a type: its number, how it is written, and the range of its parts.
#[derive(Clone, Copy)]
pub(super) struct Way { pub ty: Tv, pub way: u32, pub form: Form, pub first: u32, pub count: u32 }

/// What is known of a pattern.
#[derive(Clone, Copy)]
pub struct Taken {
    /// Its type, for a name that of the variable, and otherwise without the references
    /// that it looks through.
    pub ty: Tv,
    /// How many those are.
    pub refs: u32,
}

/// The patterns in a pattern, with the numbers of the parts of `t` that they are for.
pub(crate) fn children(parser: &Parser, tt: &Types, p: &Pat, t: Tv) -> Vec<(u32, u32)> {
    let list = &parser.extra;
    if p.kind == P::Struct { return (0..p.b).map(|i| (p.a + i * 4) as usize).map(|at| (list[at + 2], list[at + 3])).collect() }
    if p.kind == P::List {
        let list = &list[p.a as usize..(p.a + p.b) as usize];
        let Some(rest) = list.iter().position(|q| parser.is_rest(*q)) else { return list.iter().enumerate().map(|(i, &q)| (i as u32, q)).collect() };
        let (front, given) = (rest as u32, p.b - 1);
        // How many there are, if that is always the same.
        let all = tt.get(t).filter(|d| d.kind == Kind::Array).map(|d| d.len as u32);
        let part = |i: u32| match all {
            _ if i < front => i,
            Some(n) if i == front => SPAN | front << 14 | (n - (given - front)),
            None if i == front => MIDDLE | front << 14 | (given - front),
            Some(n) => n + i - p.b,
            None => BACK | given << 14 | (p.b - i),
        };
        return list.iter().enumerate().filter(|(_, q)| parser.pats[**q as usize].kind != P::Rest).map(|(i, &q)| (part(i as u32), q)).collect();
    }
    let (first, count) = if p.kind == P::Tuple { (0, tt.parts(t, Kind::Tuple).len() as u32) } else {
        (first_part(tt, t, p.c), tt.as_struct(t).map_or(1, |s| tt.variants_of(s)[p.c as usize].count))
    };
    let list = &list[p.a as usize..(p.a + p.b) as usize];
    let rest = list.iter().position(|q| parser.pats[*q as usize].kind == P::Rest).unwrap_or(list.len());
    list.iter().enumerate().filter(|(i, _)| *i != rest).map(|(i, &q)| (first + if i > rest { count + i as u32 - p.b } else { i as u32 }, q)).collect()
}
/// The number of the first value of a variant.
pub(crate) fn first_part(tt: &Types, t: Tv, way: u32) -> u32 {
    if let Some(s) = tt.as_struct(t) { return tt.variants_of(s)[way as usize].first }
    (tt.kind(t) == Some(Kind::Result)) as u32 * way
}

/// How a name is bound that does not say so itself.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode { Move, Ref, RefMut }

impl<'s> Checker<'_, '_, 's> {
    // -------------------------------------------- Making values

    /// The parts that the context wants of a type of this kind.
    fn wanted(&self, exp: Exp, kind: Kind, count: usize) -> Option<Vec<Tv>> {
        let Exp::Has(t) = exp else { return None };
        let parts = self.tt.parts(self.res(t), kind);
        (parts.len() == count).then(|| parts.to_vec())
    }

    pub(super) fn tuple(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let want = self.wanted(exp, Kind::Tuple, n.b as usize);
        let mut parts = Vec::with_capacity(n.b as usize);
        for i in 0..n.b {
            let e = self.p.extra[(n.a + i) as usize];
            let want = want.as_ref().map(|w| w[i as usize]);
            let t = self.expr(e, want.map_or(Exp::None, Exp::Has));
            if let Some(w) = want { self.coerce(e, t, w); parts.push(w); continue }
            self.keep(e, self.res(t));
            self.stays(e, self.res(t));
            parts.push(if t == NEVER { self.new_var(ANY_NEVER) } else { t });
        }
        self.made.push(id);
        self.tt.compound(Kind::Tuple, &parts)
    }

    /// `None`
    pub(super) fn nothing(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let name = [0, 0, n.b, n.b + 4, 0];
        if !self.real(name).0.is_empty() || !self.tt.frame.std && self.sigs.lookup("None").is_some() {
            return self.variant_name(id, n, name, [n.a, n.c], exp).unwrap_or_else(|| {
                self.report("unsupported", (n.start, n.end), "expected an enum variant".into(), None);
                ERR
            });
        }
        self.made.push(id);
        if n.c != 1 {
            self.report("wrong-count", (n.start, n.end), "`None` takes one type, as in `None::<i32>`".into(), None);
            return ERR;
        }
        if self.says(n.a) { self.say(id, vec![(0, n.a)]) }
        let written = self.written(n.op, n.a);
        let of = written.or_else(|| self.wanted(exp, Kind::Option, 1).map(|w| w[0]));
        let of = match of { Some(t) => t, None => self.new_var(ANY) };
        self.tt.compound(Kind::Option, &[of])
    }

    /// The number of the variant with this name. If one of many is asked for often, there is a table of them.
    fn way_named(&mut self, sym: SymId, all: &'s [crate::VariantSig], name: &[u8]) -> Option<usize> {
        let find = || all.iter().position(|v| v.name.as_bytes() == name);
        if all.len() < 64 { return find() }
        let i = self.ways.iter().position(|w| w.0 == sym).unwrap_or_else(|| { self.ways.push((sym, 0, Default::default())); self.ways.len() - 1 });
        let (_, asked, table) = &mut self.ways[i];
        *asked += 1;
        if *asked < 16 { return find() }
        if table.is_empty() { *table = all.iter().enumerate().rev().map(|(i, v)| (v.name.as_bytes(), i)).collect() }
        table.get(name).copied()
    }
    /// The variant that a name stands for, or None if it is something else. After an error in its
    /// declaration, its type is ERR.
    fn way(&mut self, name: [u32; NAME], exp: Exp) -> Option<Way> { self.way_in(name, exp, Space::Value) }
    /// What stands before `{` is looked up like a type, whatever values have its name.
    fn way_in(&mut self, [qs, qe, s, e, _]: [u32; NAME], exp: Exp, space: Space) -> Option<Way> {
        let (path, name) = self.real_in([qs, qe, s, e, 0], space);
        let (path, name) = (&*path, &*name);
        if path.is_empty() && qe != IN_TYPES {
            if !matches!(name, b"None" | b"Some" | b"Ok" | b"Err") { return self.struct_way([qs, qe, s, e, 0], name, exp) }
            if !self.tt.frame.std && let Some((_, sig)) = self.sigs.lookup(&crate::written::path(name)) {
                if matches!(sig, Sig::Fn(_) | Sig::Const(_)) { return None }
                if let Some(w) = self.struct_way([qs, qe, s, e, 0], name, exp) { return Some(w) }
            }
        }
        if path.is_empty() && qe != IN_TYPES || matches!((path, name), (b"Option", b"Some" | b"None") | (b"Result", b"Ok" | b"Err")) {
            let (kind, count, way) = match name {
                b"None" => (Kind::Option, 1, 0), b"Some" => (Kind::Option, 1, 1), b"Ok" => (Kind::Result, 2, 0), b"Err" => (Kind::Result, 2, 1),
                _ => return None,
            };
            let ty = match exp {
                Exp::Has(t) if self.tt.parts(self.res(t), kind).len() == count => self.res(t),
                _ => { let parts: Vec<Tv> = (0..count).map(|_| self.new_var(ANY)).collect(); self.tt.compound(kind, &parts) }
            };
            let form = if name == b"None" { Form::Plain } else { Form::Tuple };
            return Some(Way { ty, way, form, first: (name == b"Err") as u32, count: (form == Form::Tuple) as u32 });
        }
        if matches!(name, b"None" | b"Some" | b"Ok" | b"Err") && let Some(w) = self.alias_way([qs, qe, s, e, 0], path, name, exp, space) { return Some(w) }
        if path.starts_with(b"std::") && let Some(of) = self.library_type(path, name) { return self.struct_way([qs, qe, s, e, 0], of.as_bytes(), exp) }
        let of = if qe == IN_TYPES && matches!(&self.p.types[qs as usize].0, crate::Type::Assoc(a) if !a.2.is_empty()) {
            let t = self.qualified_in([qs, qe, s, e, 0], space)?;
            self.sigs.name(self.tt.as_struct(t).filter(|s| s.closure.is_none())?.sym).into()
        } else if qe == IN_TYPES { type_name(&self.p.types[qs as usize].0)?.into() } else if path == b"Self" { self.p.scope.this.as_ref().and_then(type_name).or(self.p.scope.owner)?.into() } else { crate::written::path(path) };
        let (sym, found) = self.tt.behind(self.tt.look(&of)?)?;
        let Sig::Struct(sig) = found else { return None };
        // The one of `Infallible` stands for none.
        if crate::is_std(sym) && self.sigs.name(sym) == "Infallible" && !self.tt.frame.std { return None }
        let way = self.way_named(sym, sig.variants.as_ref()?, name)?;
        // Keep non-stable kinds in the representation for OS error reporting.
        // They cannot be named in a program, so a match still needs a catch-all.
        if !self.tt.frame.std && crate::is_std(sym) && self.sigs.name(sym) == "ErrorKind"
            && matches!(name, b"InputOutputError" | b"TooManyOpenFiles" | b"InProgress" | b"FilesystemLoop" | b"Uncategorized") {
            self.report("unsupported", (s, e), "this ErrorKind variant is unstable in Rust; match it with `_` instead".into(), None);
            return Some(Way { ty: ERR, way: 0, form: Form::Plain, first: 0, count: 0 });
        }
        let form = sig.variants.as_ref()?[way].form;
        self.tt.at = (s, e);
        // What the context wants tells the arguments.
        let wanted = match exp { Exp::Has(t) if sig.generics.is_some() => Some(self.res(t)).filter(|t| self.tt.as_struct(*t).is_some_and(|s| s.sym == sym && !s.args.is_empty())), _ => None };
        let ty = self.qualified_in([qs, qe, s, e, 0], space).unwrap_or(ERR);
        let ty = match wanted { Some(w) if self.unify(ty, w) => w, _ => ty };
        let (first, count) = self.tt.as_struct(ty).and_then(|s| self.tt.variants_of(s).get(way)).map_or((0, 0), |v| (v.first, v.count));
        Some(Way { ty, way: way as u32, form, first, count })
    }
    /// `Rows::Ok(x)` for `type Rows = Result<Row, String>`.
    #[cold]
    #[inline(never)]
    fn alias_way(&mut self, full: [u32; NAME], path: &[u8], name: &[u8], exp: Exp, space: Space) -> Option<Way> {
        if full[1] != IN_TYPES && !matches!(self.tt.look(&crate::written::path(path)), Some((_, Sig::Alias(_)))) { return None }
        let before = self.p.diags.len();
        let t = self.qualified_in(full, space).map(|t| self.res(t));
        let kind = if matches!(name, b"None" | b"Some") { Kind::Option } else { Kind::Result };
        if let Some(ty) = t && self.tt.kind(ty) == Some(kind) {
            if let Exp::Has(w) = exp && self.tt.kind(self.res(w)) == Some(kind) { self.unify(ty, w); }
            let form = if name == b"None" { Form::Plain } else { Form::Tuple };
            return Some(Way { ty, way: matches!(name, b"Some" | b"Err") as u32, form, first: (name == b"Err") as u32, count: (form == Form::Tuple) as u32 });
        }
        // Who asks next says what is wrong.
        self.p.diags.truncate(before);
        None
    }
    /// The same for a struct that is written like a variant, as `Name(..)` or `Name`.
    fn struct_way(&mut self, full: [u32; NAME], name: &[u8], exp: Exp) -> Option<Way> {
        if !crate::modules::short(&String::from_utf8_lossy(name)).starts_with(|c: char| c.is_ascii_uppercase()) && !name.starts_with(b"std::") { return None }
        self.struct_value(full, name, exp)
    }
    fn struct_value(&mut self, full: [u32; NAME], name: &[u8], exp: Exp) -> Option<Way> {
        let text = String::from_utf8_lossy(name);
        let of = if name == b"Self" { self.p.scope.this.as_ref().and_then(type_name).or(self.p.scope.owner)?.into() } else { text };
        // An alias is the name of a type only. `Self` may be one, but means the struct.
        let (sym, found) = self.tt.look(&of)?;
        let (sym, found) = if name == b"Self" { self.tt.behind((sym, found))? } else { (sym, found) };
        let Sig::Struct(sig) = found else { return None };
        if sig.variants.is_some() || sig.form == Form::Named || sig.fields.iter().any(|f| !self.tt.sees_field(sym, f.open)) { return None }
        let wanted = match exp { Exp::Has(t) => Some(self.res(t)).filter(|t| self.tt.as_struct(*t).is_some_and(|s| s.sym == sym && !s.args.is_empty())), _ => None };
        let at = (full[2], full[3]);
        let before = std::mem::replace(&mut self.tt.at, at);
        let ty = if name == b"Self" { self.qualifier(at) } else { self.tt.named(&of).map_err(|t| self.trouble(at, t)).ok() }.unwrap_or(ERR);
        self.tt.at = before;
        let ty = match wanted { Some(w) if self.unify(ty, w) => w, _ => ty };
        Some(Way { ty, way: NONE, form: sig.form, first: 0, count: sig.fields.len() as u32 })
    }
    /// The struct or variant for which a name alone stands as a value, if it does.
    fn value_named(&mut self, (s, e): (u32, u32), hash: u32) -> Option<Way> {
        let full = [0, 0, s, e, hash];
        let (path, name) = self.real(full);
        if !path.is_empty() { return self.way(full, Exp::None).filter(|w| w.form != Form::Named) }
        // An alias is the name of a type alone.
        if !matches!(self.global(full), Some((_, Sig::Struct(_)))) { return None }
        self.struct_value(full, &name, Exp::None)
    }
    /// A variable cannot have the name of a tuple struct or variant. That of one without fields is no variable
    /// but a pattern for it, which fits if the value is of that type. Is it a variable?
    #[cold]
    #[inline(never)]
    pub(super) fn is_variable(&mut self, name: (u32, u32), hash: u32, ty: Tv, mutable: bool) -> bool {
        let text = self.p.raw(name.0, name.1);
        if text == b"self" || !text.iter().all(|c| crate::lex::is_ident(*c)) { return true }
        let Some(w) = self.value_named(name, hash) else { return true };
        // `function_value` calls its parameters like the function, with numbers in place of the hash.
        if crate::lex::hash(text) != hash { return true }
        if w.form == Form::Tuple || mutable { self.no_variable(name); return true }
        if self.unify(ty, w.ty) {
            if w.way != NONE && !self.is_only_way(w.ty, w.way) {
                let m = format!("`{}` does not cover every variant of `{}`; use `if let`, `match`, or `let .. else {{ .. }}`", self.text(name), self.show(w.ty));
                self.report("refutable-pattern", name, m, None);
            }
            return false;
        }
        self.pattern_mismatch(name, w.ty, ty);
        true
    }
    fn no_variable(&mut self, name: (u32, u32)) {
        self.report("reserved-name", name, format!("`{}` is a struct or variant that is written like this, so a variable cannot have this name", self.text(name)), None);
    }

    /// The path of a type of the library.
    fn library_type(&self, module: &[u8], name: &[u8]) -> Option<String> {
        let path = format!("{}::{}", crate::written::path(module), String::from_utf8_lossy(name));
        crate::names::find(&path).filter(|n| crate::instance::std_item(n).is_some_and(|f| matches!(f.1, Sig::Struct(_)))).map(|_| path)
    }
    /// The type of a part of a struct, enum, tuple or the like.
    pub(super) fn part_type(&self, t: Tv, i: u32) -> Tv {
        if let Some(s) = self.tt.as_struct(t) { return self.tt.fields_of(s).get(i as usize).map_or(ERR, |f| f.ty) }
        self.tt.get(t).and_then(|d| self.tt.parts_of(d).get(i as usize).copied()).unwrap_or(ERR)
    }

    /// `Some(x)` or `Type::Name(x)`, if the call `n` is one.
    pub(super) fn variant_call(&mut self, id: u32, n: Node, name: [u32; NAME], exp: Exp) -> Option<Tv> {
        let w = self.way(name, exp)?;
        if n.op == TYPED { let at = (n.b + n.c) as usize; self.typed_way(id, w.ty, [self.p.extra[at], self.p.extra[at + 1]], name) }
        self.say_type(id, name, w.way == NONE, w.ty);
        let at = (name[2], name[3]);
        let shown = self.text(if name[1] != 0 { (self.before(name).0, name[3]) } else { at });
        let right = w.ty != ERR && w.form == Form::Tuple && w.count == n.c;
        if w.ty != ERR && w.form != Form::Tuple {
            let how = if w.form == Form::Plain { "has no values; leave out the `(..)`" } else { "has named fields; write them in braces, as in `{ name: value }`" };
            self.report("wrong-variant", at, format!("`{shown}` {how}"), None);
        } else if w.ty != ERR && !right { self.wrong_count(at, w.count as usize, n.c) }
        self.type_bounds(w.ty, at);
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            if !right { self.any(a, Exp::None); continue }
            let want = self.part_type(w.ty, w.first + i);
            let t = self.expr(a, Exp::Has(want));
            self.coerce(a, t, want);
        }
        if !right { return Some(if w.form == Form::Tuple { w.ty } else { ERR }) }
        self.made.push(id);
        let parts: Vec<u32> = (0..n.c).map(|i| self.p.extra[(n.b + i) as usize]).collect();
        self.build_way(id, w, n.b, &parts);
        Some(w.ty)
    }
    /// The arguments in `Name::<i32>(x)`.
    pub(super) fn typed_way(&mut self, id: u32, t: Tv, typed: [u32; 2], name: [u32; NAME]) {
        if typed[1] == 0 || t == ERR || self.has_types(name) { return }
        let at = (name[2], name[3]);
        let (sym, args) = if let Some(s) = self.tt.as_struct(t) {
            (Some(s.sym), s.args.clone())
        } else if let Some(d) = self.tt.get(t) {
            (None, self.tt.parts_of(d).to_vec())
        } else { return };
        let count = typed[1] as usize;
        if count < args.len() && let Some(sym) = sym && let Some(g) = self.tt.generics_of(sym) && (count..args.len()).all(|i| g.defaults.iter().any(|d| d.0 as usize == i)) {
            // The others are what the defaults say, once those before them are known.
            self.typed_args(id, sym.into(), &args[..count], typed);
            for i in count..args.len() {
                let Some((_, d)) = g.defaults.iter().find(|d| d.0 as usize == i) else { continue };
                match self.tt.inside(sym, args.clone(), |tt| tt.loose_argument(d, g.type_of(i), "", At::Fn)) { 
                    // In a pattern the types may be known already.
                    Ok(t) => if !self.unify(args[i], t) { let m = format!("`{}` leaves out a type parameter, which is `{}` by default, but here it is `{}`; write it", self.text(at), self.show(t), self.show(args[i])); self.report("type-mismatch", at, m, None) },
                    Err(e) => self.trouble(at, e),
                }
            }
            return;
        }
        if args.len() != count { return self.report("wrong-count", at, format!("`{}` has {} type parameters, but {} are given", self.text(at), args.len(), typed[1]), None) }
        self.typed_args(id, sym, &args, typed)
    }
    /// In `E::<i32>::A::<i32>`, `E::<>::A::<i32>`, `Self::A::<i32>` and `Alias::A::<i32>` the types belong to what stands before the variant, so none may follow it.
    #[cold]
    fn has_types(&mut self, name: [u32; NAME]) -> bool {
        if name[1] == 0 { return false }
        let (path, _) = self.real(name);
        let has = name[1] == IN_TYPES || self.p.src(name[1], name[2]).contains(&b'<') || &*path == b"Self" || matches!(self.tt.look(&crate::written::path(&path)), Some((_, Sig::Alias(_))));
        if has {
            let at = (name[2], name[3]);
            self.report("wrong-count", at, format!("type arguments are not allowed after `{}` here; write them once, after the name of the enum or after that of its variant", self.text(at)), None);
        }
        has
    }
    fn typed_args(&mut self, id: u32, sym: Option<SymId>, args: &[Tv], typed: [u32; 2]) {
        for (i, &a) in args.iter().enumerate() {
            if self.says(typed[0] + i as u32) { self.say(id, vec![(i as u32, typed[0] + i as u32)]) }
            let number = sym.and_then(|s| self.tt.generics_of(s)).and_then(|g| g.type_of(i));
            if let Some(t) = self.written_as(BIG_TY, typed[0] + i as u32, number, false) && !self.unify(a, t) {
                let m = format!("this must be `{}`", self.show(a));
                self.report("type-mismatch", self.p.types[typed[0] as usize + i].1, m, None);
            }
        }
    }
    /// `Type::Name`, if that is a variant.
    pub(super) fn variant_name(&mut self, id: u32, n: Node, name: [u32; NAME], typed: [u32; 2], exp: Exp) -> Option<Tv> {
        let wants = self.tt.wants.len();
        let w = self.way(name, exp)?;
        if w.ty == ERR { return Some(ERR) }
        let misses = w.form == Form::Tuple && matches!(exp, Exp::Has(t) if self.tt.same(t, w.ty));
        // Its call makes the type anew, and nobody would ever say more about this one.
        if w.form == Form::Tuple && !misses { self.tt.wants.truncate(wants); return Some(self.function_value(id, n, name, typed, w.count as usize, exp)) }
        self.typed_way(id, w.ty, typed, name);
        self.say_type(id, name, w.way == NONE, w.ty);
        if w.form != Form::Plain {
            let m = format!("`{}` needs its values, as in `{0}{}`", self.text((n.start, n.end)), if misses { "(..)" } else { " { .. }" });
            self.report("wrong-variant", (n.start, n.end), m, None);
            return Some(ERR);
        }
        self.build_way(id, w, 0, &[]);
        self.made.push(id);
        Some(w.ty)
    }
    /// Make a node a value of that variant or struct, of these parts, which are in `extra` from `at` on.
    fn build_way(&mut self, id: u32, w: Way, at: u32, parts: &[u32]) {
        let mut at = at;
        if w.way == NONE {
            at = self.p.extra.len() as u32;
            self.p.extra.extend([0; NAME]);
            for (i, part) in parts.iter().enumerate() { self.p.extra.extend([0, 0, i as u32, *part]) }
        }
        let node = &mut self.p.nodes[id as usize];
        (node.op, node.kind, node.a, node.b, node.c) = (0, if w.way == NONE { K::Struct } else { K::Variant }, at, parts.len() as u32, w.way);
    }

    /// The types after the name of a pattern stand in `extra[at]`.
    fn pattern_types(&mut self, id: u32, p: Pat, at: u32, t: Tv, name: [u32; NAME]) {
        if p.flags & TYPES != 0 { self.typed_way(says::PATTERN | id, t, [self.p.extra[at as usize], self.p.extra[at as usize + 1]], name) }
        self.type_bounds(t, (name[2], name[3]));
    }
    /// The same in `Name::<i32> { .. }`.
    pub(super) fn typed_braces(&mut self, id: u32, t: Tv, way: u32, typed: [u32; 2], name: [u32; NAME]) {
        if way == NONE && let (of, short) = self.real_in(name, Space::Type) && of.is_empty() && matches!(self.sigs.lookup(&crate::written::path(&short)), Some((_, Sig::Alias(_)))) {
            return self.report("unsupported", (name[2], name[3]), "type arguments of a `type` name are not supported before braces; name the struct itself".into(), None);
        }
        self.typed_way(id, t, typed, name)
    }
    /// `Self::T` before `{ .. }`, where the trait calls a struct `T`.
    pub(super) fn own_item(&self, name: [u32; NAME]) -> Option<crate::Type> {
        let at = self.before(name).0;
        if name[1] == 0 || self.p.src(at, at + 4) != b"Self" || name[1] == IN_TYPES && Some(&self.p.types[name[0] as usize].0) != self.p.scope.this.as_ref() { return None }
        Some(crate::Type::Assoc(Box::new((self.p.scope.this.clone()?, Some(self.p.scope.of.clone()?), self.text((name[2], name[3])).into()))))
    }
    /// The type that a literal or pattern with braces names, its variant or NONE, and the range
    /// of its fields.
    pub(super) fn braces_of(&mut self, name: [u32; NAME], exp: Exp) -> (Tv, u32, u32, u32) {
        let path = self.real_in(name, Space::Type);
        let library = if path.0.starts_with(b"std::") { self.library_type(&path.0, &path.1) } else { None };
        // The name of an item in a module is a path only in the text, and `use` can give it another there.
        let item = path.0.is_empty() && name[1] != IN_TYPES && &*path.1 != b"Self";
        if (name[1] != 0 && !item || !path.0.is_empty()) && library.is_none() {
            if let Some(w) = self.way_in(name, exp, Space::Type) { return (w.ty, w.way, w.first, w.count) }
            let at = (self.before(name).0, name[3]);
            if let Some(of) = self.own_item(name) && let Ok(t) = self.tt.resolve(&of, "", At::Fn)
                && let Some(s) = self.tt.as_struct(t).filter(|s| s.closure.is_none() && s.variants.is_none()) { return (t, NONE, 0, s.count) }
            if let Some(t) = self.qualified_in(name, Space::Type) { self.no_variant(t, (name[2], name[3]), at) }
            return (ERR, NONE, 0, 0);
        }
        let at = (name[2], name[3]);
        if item && library.is_none() && matches!(&*path.1, b"Some" | b"None" | b"Ok" | b"Err") && self.tt.look(&String::from_utf8_lossy(&path.1)).is_none() {
            self.report("unsupported", at, "braces after this are not supported; write `(..)`, and nothing after `None`".into(), None);
            return (ERR, NONE, 0, 0);
        }
        let t = match library { Some(path) => self.tt.named(&path).unwrap_or(ERR), None if item => self.tt.named(&String::from_utf8_lossy(&path.1)).map_err(|t| self.trouble(at, t)).unwrap_or(ERR), None => self.qualifier(at).unwrap_or(ERR) };
        let t = match exp {
            Exp::Has(w) if let w = self.res(w) && self.tt.as_struct(w).is_some_and(|s| !s.args.is_empty()) && self.unify(t, w) => w,
            _ => t,
        };
        let Some(s) = self.tt.as_struct(t).filter(|s| s.closure.is_none()) else {
            if t != ERR { self.report("not-struct", at, format!("`{}` has no fields that can be written in braces; make a value of it with one of its functions", self.show(t)), None) }
            return (ERR, NONE, 0, 0);
        };
        let (count, choice) = (s.count, s.variants.is_some());
        if choice {
            self.report("wrong-variant", at, format!("`{}` is an enum; name one of its variants, as in `{0}::Name`", self.text(at)), None);
            return (ERR, NONE, 0, 0);
        }
        (t, NONE, 0, count)
    }
    #[cold]
    pub(super) fn no_variant(&mut self, t: Tv, name: (u32, u32), whole: (u32, u32)) {
        let owner = self.show(t);
        let Some(s) = self.tt.as_struct(t).filter(|s| s.variants.is_some()) else {
            return self.report("unknown-variant", whole, format!("`{owner}` is not an enum, so it has no variants"), None);
        };
        let near = suggest(self.p.src(name.0, name.1), self.tt.variants_of(s).iter().map(|v| v.name.as_bytes()));
        self.report("unknown-variant", name, format!("`{owner}` has no variant `{}`", self.text(name)), near.map(|s| use_instead(name, s)));
    }

    // -------------------------------------------- Patterns

    /// Check a pattern for a value of type `t`, and declare its variables. `mode`: how names
    /// are bound. `names`: those of the whole pattern so far.
    pub(super) fn pat(&mut self, id: u32, t: Tv, mode: Mode, names: &mut Vec<(u32, Mode)>) {
        let p = self.p.pats[id as usize];
        let (at, mut t, mut mode) = ((p.start, p.end), self.res(t), mode);
        if p.kind == P::Bind { return self.bind_name(id, p, t, mode, names) }
        // Is it only a constant after all?
        let mut value = if p.kind == P::Value { p.a } else { NONE };
        if p.flags & BUILT != 0 && p.kind != P::Bind {
            let ty = self.innermost(t);
            return self.variant_pattern(id, p, Way { ty, way: p.c, form: if p.b > 0 { Form::Tuple } else { Form::Plain }, first: if self.tt.as_struct(ty).is_some() { p.c } else { 0 }, count: p.b }, t, mode, names);
        }
        if p.kind == P::Path {
            let name = self.name_before(p.a);
            match self.way(name, Exp::Has(self.innermost(t))) {
                Some(w) => { self.pattern_types(id, p, p.a, w.ty, name); self.say_type(says::PATTERN | id, name, w.way == NONE, w.ty); return self.variant_pattern(id, p, w, t, mode, names) }
                None if name[1] != 0 || !self.real(name).0.is_empty() => {
                    value = self.constant_node(K::Long, at, [p.a - NAME as u32, 0, 0]);
                    if p.flags & TYPES != 0 { self.p.nodes[value as usize].op = TYPED }
                }
                // A path that a macro got is never a variable.
                None if p.flags & TYPES == 0 && let Some((_, Sig::Const(c))) = self.global(name) && !c.place => {
                    let scope = std::mem::take(&mut self.scope);
                    let node = self.constant_node(K::Path, at, [name[2], name[3], name[4]]);
                    let q = &mut self.p.pats[id as usize];
                    (q.kind, q.a) = (P::Value, node);
                    self.pat(id, t, mode, names);
                    self.scope = scope;
                    return;
                }
                None => { self.report("unknown-variant", at, format!("`{}` is no variant or constant", self.text(at)), None); return self.no_pattern(id) }
            }
        }
        if p.kind == P::Value || value != NONE {
            let named = matches!(self.node(value).kind, K::Path | K::Long);
            let have = self.expr(value, Exp::None);
            let have = self.res(have);
            // Only a constant with a name, or a text, is compared as what it is.
            let refs = if named || have == REF_STR { 0 } else { self.look_through(&mut t, &mut mode) };
            if named && have != ERR && t != ERR && let Node { kind: K::Table, a, .. } = self.node(value) {
                if !self.unify(have, t) { self.pattern_mismatch(at, have, t); return self.no_pattern(id) }
                let tree = self.p.trees[a as usize].clone();
                if let Err((code, m)) = self.like_tree(id, at, &tree, have) { self.report(code, at, m, None); self.no_pattern(id) }
                return;
            }
            if have != ERR && t != ERR && !matches!(self.node(value).kind, K::Const | K::Str | K::Lit | K::Float | K::Char | K::Bool | K::Neg) {
                self.report("unsupported", at, "only a constant can stand here; bind a variable and compare in a guard, as in `x if x == VALUE`".into(), None);
            } else if !self.unify(have, t) { self.pattern_mismatch(at, have, t) }
            if self.node(value).kind == K::Const && (have == F64 && f64::from_bits(self.bits(value)).is_nan() || have == F32 && f32::from_bits(self.bits(value) as u32).is_nan()) {
                self.report("bad-pattern", at, "NaN is not equal to anything, so this never fits; use `.is_nan()`".into(), None);
            }
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a) = (P::Value, value);
            self.c.pats[id as usize] = Taken { ty: have, refs };
            return;
        }
        match p.kind {
            P::Rest => { self.report("syntax", at, "`..` can only stand in the `(..)` or `[..]` around several parts; for any value write `_`".into(), None); self.no_pattern(id) }
            P::Wild => self.c.pats[id as usize] = Taken { ty: t, refs: 0 },
            P::Err => self.no_pattern(id),
            P::Range => {
                let refs = self.look_through(&mut t, &mut mode);
                let mut ty = ERR;
                for e in [p.a, p.b] {
                    if e == NONE { continue }
                    let have = self.expr(e, Exp::None);
                    let have = self.res(have);
                    if have == ERR { ty = ERR; break }
                    if !self.is_int(have) && !self.is_float(have) && have != CHAR {
                        self.report("bad-pattern", self.span(e), format!("a range can only be one of numbers or characters, not of `{}`", self.show(have)), None);
                        return self.no_pattern(id);
                    }
                    if !matches!(self.node(e).kind, K::Const | K::Lit | K::Float | K::Char | K::Neg) {
                        self.report("unsupported", self.span(e), "only a constant can stand here; bind a variable and compare in a guard, as in `x if x == VALUE`".into(), None);
                        return self.no_pattern(id);
                    }
                    if !self.unify(have, t) { self.pattern_mismatch(self.span(e), have, t); return self.no_pattern(id) }
                    ty = have;
                }
                self.c.pats[id as usize] = Taken { ty, refs };
                self.ranges.push(id);
            }
            P::Ref => {
                if mode != Mode::Move {
                    self.report("bad-pattern", at, "this value is already looked at through a reference, so a `&` in the pattern has no place here; leave it out, and write `*` where the value is used".into(), None);
                    return self.no_pattern(id);
                }
                let kind = if p.flags & MUTABLE != 0 { Kind::RefMut } else { Kind::Ref };
                let inner = match self.pointee(t) {
                    Some((k, inner)) if k == kind && inner != STR => inner,
                    None if self.is_unknown(t) => { let v = self.new_var(ANY); let r = self.tt.def(kind, v, 0); self.unify(r, t); v }
                    None if t == ERR => ERR,
                    _ => {
                        let m = format!("this pattern is for a `{}`, but the value is of type `{}`", if kind == Kind::Ref { "&" } else { "&mut" }, self.show(t));
                        let fix = Fix { description: "leave out the `&`".into(), start: p.start, end: self.p.pats[p.a as usize].start, replacement: String::new() };
                        self.report("type-mismatch", at, m, Some(fix));
                        ERR
                    }
                };
                self.c.pats[id as usize] = Taken { ty: inner, refs: 1 };
                let outer = self.behind_and;
                self.behind_and |= kind == Kind::Ref;
                self.pat(p.a, inner, Mode::Move, names);
                self.behind_and = outer;
            }
            P::Or => {
                let before = names.len();
                let mut first = vec![];
                let outer = std::mem::take(&mut self.same);
                for i in 0..p.b {
                    let q = self.p.extra[(p.a + i) as usize];
                    // Every one must bind the same names, to the same variables.
                    names.truncate(before);
                    self.same = if i > 0 { first.clone() } else { outer.clone() };
                    self.pat(q, t, mode, names);
                    if i == 0 { first = names[before..].to_vec(); continue }
                    let missing = first.iter().find(|a| !names[before..].iter().any(|b| b.0 == a.0));
                    if let Some(&(d, _)) = missing.or_else(|| names[before..].iter().find(|b| !first.iter().any(|a| a.0 == b.0))) {
                        let d = self.c.decls[d as usize];
                        self.report("missing-binding", at, format!("`{}` must be in every one of these patterns, because it is used for all of them", self.text((d.start, d.end))), None);
                        break;
                    }
                }
                self.same = outer;
                names.truncate(before);
                names.extend(first);
                self.c.pats[id as usize] = Taken { ty: t, refs: 0 };
            }
            P::Tuple => {
                let refs = self.look_through(&mut t, &mut mode);
                let list: Vec<u32> = self.p.extra[p.a as usize..(p.a + p.b) as usize].to_vec();
                let rest = self.rest(&list);
                let given = list.len() - rest.is_some() as usize;
                if self.is_unknown(t) {
                    let parts: Vec<Tv> = (0..given).map(|_| self.new_var(ANY)).collect();
                    let new = self.tt.compound(Kind::Tuple, &parts);
                    self.unify(new, t);
                    t = new;
                }
                let parts = self.tt.parts(t, Kind::Tuple).to_vec();
                let is = t == UNIT || !parts.is_empty();
                if t != ERR && (!is || if rest.is_some() { parts.len() < given } else { parts.len() != given }) {
                    let m = format!("this pattern is for a tuple of {given}{}, but the value is of type `{}`", if rest.is_some() { " or more" } else { "" }, self.show(t));
                    self.report("type-mismatch", at, m, None);
                    t = ERR;
                }
                self.c.pats[id as usize] = Taken { ty: t, refs };
                self.parts_of(&list, rest, t, 0, parts.len() as u32, mode, names);
            }
            P::List => {
                let whole = t;
                let refs = self.look_through(&mut t, &mut mode);
                if p.flags & BYTES != 0 && t != ERR {
                    // As for text, nothing looks through more than its own `&`.
                    let bytes = self.tt.def(Kind::Array, U8, p.b as u64);
                    let fits = match self.tt.kind(t) { Some(Kind::Slice) => self.tt.get(t).is_some_and(|d| self.res(d.elem) == U8), _ => self.unify(t, bytes) };
                    if !fits || refs != 1 || self.tt.kind(whole) != Some(Kind::Ref) {
                        let have = self.tt.def(Kind::Ref, bytes, 0);
                        self.pattern_mismatch(at, have, whole);
                        return self.no_pattern(id);
                    }
                }
                let list: Vec<u32> = self.p.extra[p.a as usize..(p.a + p.b) as usize].to_vec();
                t = self.list_of(at, t, &list);
                self.c.pats[id as usize] = Taken { ty: t, refs };
                let elem = self.tt.get(t).map_or(ERR, |d| d.elem);
                self.c.splits |= self.tt.kind(t) == Some(Kind::Array);
                for &q in &list {
                    if self.p.pats[q as usize].kind == P::Rest { continue }
                    let of = match self.tt.get(t) {
                        _ if !self.p.is_rest(q) => elem,
                        Some(d) if d.kind == Kind::Array => self.tt.def(Kind::Array, elem, d.len + 1 - list.len() as u64),
                        _ => t,
                    };
                    self.pat(q, of, mode, names);
                }
            }
            P::Variant => {
                let name = self.name_before(p.a);
                let Some(w) = self.way(name, Exp::Has(self.innermost(t))) else {
                    if name[1] == 0 && self.value_named((name[2], name[3]), name[4]).is_some() { self.small_letter((name[2], name[3])) }
                    else if name[1] != 0 { if let Some(t) = self.qualified(name) { self.no_variant(t, (name[2], name[3]), at) } }
                    else if let Some((_, Sig::Alias(_))) = self.global(name) { self.only_a_type("unknown-variant", (name[2], name[3])) }
                    else {
                        self.report("unknown-variant", (name[2], name[3]), format!("there is no variant `{}`; write `Type::{0}`", self.unknown(name)), None);
                    }
                    let list: Vec<u32> = self.p.extra[p.a as usize..(p.a + p.b) as usize].to_vec();
                    for q in list { self.pat(q, ERR, mode, names) }
                    return self.no_pattern(id);
                };
                self.pattern_types(id, p, p.a + p.b, w.ty, name);
                self.say_type(says::PATTERN | id, name, w.way == NONE, w.ty);
                self.variant_pattern(id, p, w, t, mode, names)
            }
            P::Struct => {
                let refs = self.look_through(&mut t, &mut mode);
                let name = self.name_before(p.a);
                let (ty, way, first, count) = self.braces_of(name, Exp::Has(t));
                if p.flags & TYPES != 0 { let at = (p.a + p.b * 4) as usize; self.typed_braces(says::PATTERN | id, ty, way, [self.p.extra[at], self.p.extra[at + 1]], name) }
                self.type_bounds(ty, (name[2], name[3]));
                if ty != ERR && !self.unify(ty, t) { self.pattern_mismatch(at, ty, t) }
                self.say_type(says::PATTERN | id, name, way == NONE, ty);
                self.p.pats[id as usize].c = way;
                self.c.pats[id as usize] = Taken { ty, refs };
                let mut seen = vec![false; count as usize];
                let mut unknown = false;
                for i in 0..p.b as usize {
                    let at = p.a as usize + i * 4;
                    let [fs, fe, _, q] = [0, 1, 2, 3].map(|k| self.p.extra[at + k]);
                    let k = self.field_number(ty, (fs, fe), first, count);
                    if let Some(k) = k {
                        self.p.extra[at + 2] = first + k;
                        if std::mem::replace(&mut seen[k as usize], true) {
                            self.report("duplicate-name", (fs, fe), format!("field `{}` is named twice", self.text((fs, fe))), None);
                        }
                    } else if ty != ERR {
                        unknown = true;
                        self.no_field(ty, (fs, fe));
                    }
                    let want = k.map_or(ERR, |k| self.part_type(ty, first + k));
                    self.pat(q, want, mode, names);
                }
                if ty != ERR && !unknown && p.flags & OPEN == 0 && seen.contains(&false) {
                    let s = self.tt.as_struct(ty).map_or(&[][..], |s| &self.tt.fields_of(s)[first as usize..]);
                    let missing: Vec<String> = s.iter().zip(&seen).filter(|f| !f.1 && !self.tt.is_private(f.0)).map(|f| format!("`{}`", f.0.name)).collect();
                    let m = format!("the pattern leaves out {}; name it, or write `..` at the end", if missing.is_empty() { "what is private".into() } else { missing.join(", ") });
                    let before = self.p.raw(p.start, p.end - 1).trim_ascii_end();
                    let text = match before.last() { Some(b'{') => " .. ", Some(b',') => " ..", _ => ", .." };
                    self.report("missing-field", at, m, Some(insert(p.start + before.len() as u32, text, "leave out the rest")));
                }
            }
            P::Bind | P::Value | P::Path => {}
        }
    }
    /// The pattern that is only for this value of type `t`: rustc takes a constant apart like this.
    fn like_tree(&mut self, id: u32, at: (u32, u32), tree: &Tree, t: Tv) -> Result<(), (&'static str, String)> {
        let t = self.res(t);
        let no = || ("unsupported", "this constant cannot stand for a pattern; bind a variable and compare in a guard, as in `x if x == VALUE`".to_string());
        // What the parts are, their types, and what is made of them.
        let (parts, types, kind, way): (Vec<Arc<Tree>>, Vec<Tv>, P, u32) = match (tree, self.tt.get(t)) {
            (Tree::Bits(_) | Tree::Bits128(_) | Tree::Text(_), _) => {
                let node = self.constant_node(K::Str, at, [0; 3]);
                match tree {
                    Tree::Bits(v) if t < STRUCT => self.set_constant(node, *v),
                    Tree::Bits128(v) if is_128_ty(t) => self.set_constant128(node, *v),
                    Tree::Text(s) if t == REF_STR => { self.p.strs.push(s.clone()); self.p.nodes[node as usize].a = self.p.strs.len() as u32 - 1 }
                    _ => return Err(no()),
                }
                if t == F64 && f64::from_bits(self.bits(node)).is_nan() || t == F32 && f32::from_bits(self.bits(node) as u32).is_nan() {
                    return Err(("bad-pattern", "NaN is not equal to anything, so this never fits; use `.is_nan()`".into()));
                }
                self.c.tys[node as usize] = t;
                (self.p.pats[id as usize].kind, self.p.pats[id as usize].a) = (P::Value, node);
                self.c.pats[id as usize] = Taken { ty: t, refs: 0 };
                return Ok(());
            }
            (Tree::Parts(_, v), None) if t == UNIT && v.is_empty() => (vec![], vec![], P::Tuple, NONE),
            (Tree::Parts(way, v), None) => {
                let Some(s) = self.tt.as_struct(t).filter(|s| s.closure.is_none() && !s.object && !crate::is_std(s.sym)) else { return Err(no()) };
                if !self.tt.derives(s, Known::PartialEq) || !self.tt.is_eq(&self.tt.vars, t) {
                    return Err(("bad-pattern", format!("only a constant whose type derives `PartialEq` can stand in a pattern, and `{}` does not; compare in a guard, as in `x if x == VALUE`", self.show(t))));
                }
                let (first, count) = match &s.variants { Some(_) => self.tt.variants_of(s).get(*way as usize).map_or((0, 0), |v| (v.first, v.count)), None => (0, v.len() as u32) };
                let types = self.tt.fields_of(s)[first as usize..][..count as usize].iter().map(|f| f.ty).collect();
                (v.clone(), types, if s.variants.is_some() { P::Variant } else { P::Struct }, *way)
            }
            (Tree::Parts(way, v), Some(d)) if d.kind.is_compound() => {
                let from = if d.kind == Kind::Result { *way as usize } else { 0 };
                (v.clone(), self.tt.parts_of(d)[from..].to_vec(), if d.kind == Kind::Tuple { P::Tuple } else { P::Variant }, *way)
            }
            (Tree::Link(of), Some(d)) if d.kind == Kind::Ref => {
                let q = self.new_pattern(at);
                let q2 = &mut self.p.pats[id as usize];
                (q2.kind, q2.a, q2.b, q2.flags) = (P::Ref, q, 0, 0);
                let to = self.res(d.elem);
                self.c.pats[id as usize] = Taken { ty: to, refs: 1 };
                return self.like_tree(q, at, of, to);
            }
            (Tree::List(_) | Tree::Bytes(_) | Tree::Repeat(..), Some(d)) if matches!(d.kind, Kind::Array | Kind::Slice) => {
                let list: Vec<Arc<Tree>> = match tree {
                    Tree::List(v) => v.clone(),
                    Tree::Bytes(b) => b.iter().map(|b| Tree::Bits(*b as u64).into()).collect(),
                    Tree::Repeat(of, n) if *n < MOST_ELEMENTS as u64 => vec![of.clone(); *n as usize],
                    _ => return Err(no()),
                };
                if list.len() >= MOST_ELEMENTS as usize { return Err(no()) }
                self.c.splits |= d.kind == Kind::Array;
                let types = vec![d.elem; list.len()];
                (list, types, P::List, NONE)
            }
            _ => return Err(no()),
        };
        if types.len() < parts.len() { return Err(no()) }
        let list: Vec<u32> = parts.iter().map(|_| self.new_pattern(at)).collect();
        self.p.extra.extend([0, 0, at.0, at.1, 0]);
        let a = self.p.extra.len() as u32;
        for (k, q) in list.iter().enumerate() { if kind == P::Struct { self.p.extra.extend([at.0, at.1, k as u32, *q]) } else { self.p.extra.push(*q) } }
        let q = &mut self.p.pats[id as usize];
        (q.kind, q.a, q.b, q.c, q.flags) = (kind, a, list.len() as u32, if kind == P::Struct { NONE } else { way }, 0);
        self.c.pats[id as usize] = Taken { ty: t, refs: 0 };
        for ((q, tree), t) in list.into_iter().zip(&parts).zip(types) { self.like_tree(q, at, tree, t)? }
        Ok(())
    }
    fn new_pattern(&mut self, (start, end): (u32, u32)) -> u32 {
        self.p.pats.push(Pat { start, end, a: 0, b: 0, c: NONE, kind: P::Wild, flags: 0 });
        self.c.pats.push(Taken { ty: ERR, refs: 0 });
        self.p.pats.len() as u32 - 1
    }
    /// The type of what a pattern such as `[a, .., b]` is for, or ERR if it is not for a `t`.
    fn list_of(&mut self, at: (u32, u32), t: Tv, list: &[u32]) -> Tv {
        let rest = list.iter().filter(|q| self.p.is_rest(**q)).count();
        let given = (list.len() - rest) as u64;
        let few = |n: u64| n < MOST_ELEMENTS as u64;
        // The pattern may say how long the array is.
        if rest == 0 && let Some(d) = self.tt.get(t) && d.kind == Kind::Array && let len = self.tt.vars.find(self.tt.len_type(d.len)) && is_var(len) && self.unify(len, self.tt.number(given)) { return self.list_of(at, self.res(t), list) }
        if rest == 0 && self.must_fit && self.may_follow(t) && few(given) { let elem = self.new_var(ANY); let array = self.tt.def(Kind::Array, elem, given); self.unify(t, array); return self.res(t) }
        let m = match self.tt.get(t) {
            _ if t == ERR => return ERR,
            _ if rest > 1 => "`..` can only stand here once".to_string(),
            _ if !few(given) => "a pattern with so many elements is not supported".into(),
            Some(d) if d.kind == Kind::Slice => return t,
            Some(d) if d.kind == Kind::Array && self.tt.number_of(self.tt.vars.find(self.tt.len_type(d.len))).is_none() => "the length of this array is not known here, so a pattern cannot say what its elements are; use a slice of it, `&a[..]`".into(),
            Some(d) if d.kind == Kind::Array && if rest > 0 { d.len < given } else { d.len != given } => format!("this pattern is for {}{given} elements, but the array has {}", if rest > 0 { "at least " } else { "" }, d.len),
            Some(d) if d.kind == Kind::Array && rest > 0 && !few(d.len) => "patterns with `..` for such a long array are not supported; use a slice of it, `&a[..]`".into(),
            Some(d) if d.kind == Kind::Array => return t,
            _ if self.is_unknown(t) => "the type of this value must be known before a pattern takes it apart; declare it".into(),
            Some(d) if d.kind == Kind::Vec => format!("a `[..]` pattern is for an array or a slice, but the value is of type `{}`; write `.as_slice()` after it", self.show(t)),
            _ => format!("a `[..]` pattern is for an array or a slice, but the value is of type `{}`", self.show(t)),
        };
        let code = if rest > 1 { "syntax" } else if self.is_unknown(t) { "unknown-type" } else if m.contains("not supported") { "unsupported" } else { "type-mismatch" };
        self.report(code, at, m, None);
        ERR
    }
    /// The number of the field with this name, of those of a variant.
    pub(super) fn field_number(&self, t: Tv, at: (u32, u32), first: u32, count: u32) -> Option<u32> {
        let s = self.tt.as_struct(t)?;
        let name = self.p.src(at.0, at.1);
        self.tt.fields_of(s)[first as usize..][..count as usize].iter().position(|f| f.name.as_bytes() == name && !self.tt.is_private(f)).map(|k| k as u32)
    }
    fn no_pattern(&mut self, id: u32) {
        self.c.pats[id as usize] = Taken { ty: ERR, refs: 0 };
        self.p.pats[id as usize].kind = P::Err;
    }
    #[cold]
    fn pattern_mismatch(&mut self, at: (u32, u32), have: Tv, want: Tv) {
        if have == ERR || want == ERR { return }
        let mut m = format!("this pattern is for a `{}`, but the value is of type `{}`", self.show(have), self.show(want));
        if have == REF_STR && self.behind(want) == STRING { m.push_str("; match on `.as_str()` of it") }
        self.report("type-mismatch", at, m, None);
    }
    /// The type without the references around it.
    fn innermost(&self, mut t: Tv) -> Tv { while self.tt.is_ref(t) { t = self.behind(t) } t }
    /// Look through references to the value that a pattern is about: how many.
    fn look_through(&mut self, t: &mut Tv, mode: &mut Mode) -> u32 {
        let mut refs = 0;
        while let Some(d) = self.tt.get(*t) && matches!(d.kind, Kind::Ref | Kind::RefMut) {
            refs += 1;
            *t = self.res(d.elem);
            // Through a `&`, nothing can be changed any more.
            *mode = if d.kind == Kind::Ref || *mode == Mode::Ref { Mode::Ref } else { Mode::RefMut };
        }
        refs
    }
    /// Where the `..` is.
    fn rest(&mut self, list: &[u32]) -> Option<usize> {
        let mut found = None;
        for (i, &q) in list.iter().enumerate() {
            let q = self.p.pats[q as usize];
            if q.kind != P::Rest { continue }
            if found.is_some() { self.report("syntax", (q.start, q.end), "`..` can only stand here once".into(), None) }
            found = found.or(Some(i));
        }
        found
    }
    /// Patterns for parts of a value: `count` from `first` on, of which `..` leaves some out.
    fn parts_of(&mut self, list: &[u32], rest: Option<usize>, t: Tv, first: u32, count: u32, mode: Mode, names: &mut Vec<(u32, Mode)>) {
        for (i, &q) in list.iter().enumerate() {
            if self.p.pats[q as usize].kind == P::Rest { continue }
            let k = if rest.is_some_and(|r| i > r) { (count + i as u32).wrapping_sub(list.len() as u32) } else { i as u32 };
            let part = if t == ERR || k >= count { ERR } else { self.part_type(t, first + k) };
            self.pat(q, part, mode, names);
        }
    }
    fn variant_pattern(&mut self, id: u32, p: Pat, w: Way, mut t: Tv, mut mode: Mode, names: &mut Vec<(u32, Mode)>) {
        let at = (p.start, p.end);
        let refs = self.look_through(&mut t, &mut mode);
        if w.ty != ERR && !self.unify(w.ty, t) { self.pattern_mismatch(at, w.ty, t) }
        let list: Vec<u32> = if p.kind == P::Variant { self.p.extra[p.a as usize..(p.a + p.b) as usize].to_vec() } else { vec![] };
        let rest = self.rest(&list);
        let given = (list.len() - rest.is_some() as usize) as u32;
        let form = if p.kind == P::Variant { Form::Tuple } else { Form::Plain };
        let mut ty = w.ty;
        if ty != ERR && form != w.form {
            let m = match w.form {
                Form::Plain => "this variant has no values; leave out the `(..)`".into(),
                Form::Tuple => format!("this variant has values; write `{}(..)`", self.text(at)),
                Form::Named => "this variant has named fields; write `{ .. }` after its name".to_string(),
            };
            self.report("wrong-variant", at, m, None);
            ty = ERR;
        } else if ty != ERR && (given > w.count || rest.is_none() && given != w.count) {
            let m = format!("this variant has {} value{}, but the pattern has {given}", w.count, if w.count == 1 { "" } else { "s" });
            self.report("wrong-argument-count", at, m, None);
            ty = ERR;
        }
        if w.way == NONE {
            // It is a struct, whose patterns say for which field each is.
            let at = self.p.extra.len() as u32;
            let mut count = 0;
            for (i, q) in list.iter().enumerate().filter(|(i, _)| Some(*i) != rest) {
                let k = if rest.is_some_and(|r| i > r) { (w.count + i as u32).wrapping_sub(list.len() as u32) } else { i as u32 };
                self.p.extra.extend([0, 0, k, *q]);
                count += 1;
            }
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a, q.b, q.c) = (P::Struct, at, count, NONE);
        } else {
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.c) = (P::Variant, w.way);
            if form == Form::Plain { q.b = 0 }
        }
        self.c.pats[id as usize] = Taken { ty, refs };
        self.parts_of(&list, rest, ty, w.first, w.count, mode, names);
    }

    /// A node for a constant that a pattern names.
    fn constant_node(&mut self, kind: K, (start, end): (u32, u32), [a, b, c]: [u32; 3]) -> u32 {
        self.p.nodes.push(Node { start, end, a, b, c, kind, op: 0, flags: 0, depth: 0 });
        self.c.tys.push(ERR);
        self.p.nodes.len() as u32 - 1
    }
    fn bits(&self, id: u32) -> u64 { let n = self.node(id); n.a as u64 | (n.b as u64) << 32 }

    /// A name in a pattern: a variable, or a constant.
    fn bind_name(&mut self, id: u32, p: Pat, mut t: Tv, mode: Mode, names: &mut Vec<(u32, Mode)>) {
        let [s, e, hash, sub] = [0, 1, 2, 3].map(|k| self.p.extra[(p.a + k) as usize]);
        // The name of a struct without fields is a pattern for that.
        if p.flags == 0 && hash != HIDDEN && sub == NONE && (self.p.src(s, s + 1)[0].is_ascii_uppercase() || !self.p.uses.is_empty()) && matches!(self.global([0, 0, s, e, hash]), Some((_, Sig::Struct(s))) if s.form == Form::Plain && s.variants.is_none()) {
            self.p.extra.extend([0, 0, s, e, hash]);
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a) = (P::Path, self.p.extra.len() as u32);
            return self.pat(id, t, mode, names);
        }
        // `use` can bring in a variant or constant.
        if (self.sigs.has_uses() || !self.p.uses.is_empty()) && p.flags == 0 && hash != HIDDEN && sub == NONE && let name = [0, 0, s, e, hash] && !self.real(name).0.is_empty() {
            self.p.extra.extend(name);
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a) = (P::Path, self.p.extra.len() as u32);
            return self.pat(id, t, mode, names);
        }
        if hash != HIDDEN && self.sigs.any_consts() && !self.tt.frame.std && let Some((_, Sig::Const(c))) = self.global([0, 0, s, e, hash]) {
            if p.flags != 0 || sub != NONE || c.place {
                self.report("reserved-name", (s, e), format!("`{}` is a constant or static, so a variable cannot have this name", self.text((s, e))), None);
                return self.no_pattern(id);
            }
            // Variables do not hide it here.
            let scope = std::mem::take(&mut self.scope);
            let node = self.constant_node(K::Path, (s, e), [s, e, hash]);
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a) = (P::Value, node);
            self.pat(id, t, mode, names);
            self.scope = scope;
            return;
        }
        if (p.flags & BY_REFERENCE != 0 || sub != NONE) && !self.tt.frame.std && self.value_named((s, e), hash).is_some() { self.no_variable((s, e)); return self.no_pattern(id) }
        if p.flags & SPREAD == 0 && sub != NONE && self.p.pats[sub as usize].kind == P::Rest {
            self.report("syntax", (p.start, p.end), "a name for `..` can only stand in the `[..]` of an array or slice".into(), None);
            return self.no_pattern(id);
        }
        let mut how = mode;
        if p.flags & (BY_REFERENCE | MUTABLE) != 0 {
            if mode != Mode::Move {
                let m = "this value is already looked at through a reference, so names are bound as references; leave out the `ref` or `mut` here";
                self.report("bad-pattern", (p.start, p.end), m.into(), Some(crate::Fix { description: "leave it out".into(), start: p.start, end: s, replacement: String::new() }));
                t = ERR;
            } else if p.flags & BY_REFERENCE != 0 { (how, self.by_mut) = if p.flags & MUTABLE != 0 { (Mode::RefMut, true) } else { (Mode::Ref, self.by_mut) } }
        }
        let mut ty = t;
        if how == Mode::Move && self.tt.kind(t) == Some(Kind::Slice) {
            let name = self.text((s, e));
            self.report("unsized-value", (p.start, p.end), format!("`{name}` would be a slice, which has no fixed size; make it a reference, with `ref {name} @ ..`"), None);
            (ty, t) = (ERR, ERR);
        }
        if how != Mode::Move && t != ERR {
            if how == Mode::RefMut && self.behind_and {
                self.report("immutable-reference", (p.start, p.end), "this is behind a `&`, so it cannot be changed; leave out the `mut`".into(), None);
            }
            ty = self.tt.def(if how == Mode::Ref { Kind::Ref } else { Kind::RefMut }, t, 0);
            self.c.needs_flow = true;
        } else if how == Mode::Move { self.c.needs_flow |= !self.tt.is_copy(&self.tt.vars, t) }
        if how != mode { self.by_ref = true }
        self.p.pats[id as usize].flags |= if mode != Mode::Move { IMPLICIT } else { 0 };
        let same = |c: &Self, d: u32| { let d = &c.c.decls[d as usize]; d.hash == hash && c.p.raw(d.start, d.end) == c.p.src(s, e) && c.p.sees(s, d.start) };
        let told = names.iter().any(|n| same(self, n.0));
        if told { self.report("duplicate-name", (s, e), format!("`{}` is bound more than once in this pattern", self.text((s, e))), None) }
        let known = self.same.iter().copied().find(|n| same(self, n.0));
        let d = match known {
            // Bound by the pattern before a `|` too.
            Some((d, other)) => {
                let want = self.res(self.c.decls[d as usize].ty);
                if ty != ERR && !told && (other != how || !self.unify(ty, want)) {
                    let m = format!("`{}` is a `{}` here, but a `{}` in the pattern before", self.text((s, e)), self.show(ty), self.show(want));
                    self.report("type-mismatch", (s, e), m, None);
                }
                if self.c.decls[d as usize].mutable != (p.flags & (MUTABLE | BY_REFERENCE) == MUTABLE) {
                    self.report("type-mismatch", (s, e), format!("`{}` must be `mut` in all of these patterns, or in none", self.text((s, e))), None);
                }
                d
            }
            None => self.declare((s, e), hash, ty, p.flags & (MUTABLE | BY_REFERENCE) == MUTABLE, true),
        };
        self.p.pats[id as usize].b = d;
        self.c.pats[id as usize] = Taken { ty, refs: 0 };
        names.push((d, how));
        if sub != NONE && p.flags & SPREAD == 0 {
            let before = names.len();
            self.pat(sub, t, mode, names);
            if how == Mode::RefMut && self.guarded && names.len() > before {
                let m = format!("in an arm with a guard, `{}` cannot be a `&mut` to a value of which another name takes a part", self.text((s, e)));
                self.report("bad-pattern", (p.start, p.end), m, None);
            }
        }
    }

    /// Check the pattern `p` for the value of the node `of`, whose type is `t`.
    pub(super) fn takes(&mut self, p: u32, of: u32, t: Tv) {
        let from = self.c.decls.len();
        let same = std::mem::take(&mut self.same);
        self.pat(p, t, Mode::Move, &mut vec![]);
        self.same = same;
        let (mut keeps, mut address) = (false, false);
        let fixed = self.is_fixed(of);
        for d in from..self.c.decls.len() {
            let ty = self.res(self.c.decls[d].ty);
            self.tt.touch(ty);
            let is_ref = self.tt.is_ref(ty);
            // A reference that was in the value already has an address.
            address |= is_ref;
            keeps |= ty >= DEF && self.tt.holds(&self.tt.vars, ty) && !(fixed && !is_ref);
            self.c.decls[d].fixed = fixed && !is_ref;
            self.owning |= self.tt.sure(ty, |tt| tt.owns(&tt.vars, ty));
        }
        if keeps { (self.c.keeps, self.c.needs_flow) = (true, true) }
        if std::mem::take(&mut self.by_mut) { self.will_change(of) }
        // `ref` may borrow the reference itself.
        if address { if self.by_ref && self.tt.is_ref(t) { self.keep_place(of) } else { self.fix_address(of) } }
    }

    /// The value that these patterns take apart: its type, which may be that of a place.
    fn taken(&mut self, of: u32, list: &[u32]) -> Tv {
        let t = self.any(of, Exp::None);
        let t = self.res(t);
        self.stays(of, t);
        if t >= DEF && self.tt.is_unsized(t) {
            if self.tt.kind(t) == Some(Kind::Slice) { return self.behind_one(of, t, list) }
            // Rust has it, but there is nothing to match on.
            return self.unsized_value(of, t, Exp::None);
        }
        if t == NEVER { self.new_var(ANY_NEVER) } else { t }
    }

    /// `match v[..] { p => .. }` is `match &v[..] { &p => .. }`, or the same with `&mut` for a `ref mut`.
    fn behind_one(&mut self, of: u32, t: Tv, list: &[u32]) -> Tv {
        let within = |c: &Self, p: Pat| list.iter().any(|q| { let q = c.p.pats[*q as usize]; q.start <= p.start && p.end <= q.end });
        let change = self.p.pats.iter().any(|p| p.flags & (BY_REFERENCE | MUTABLE) == BY_REFERENCE | MUTABLE && within(self, *p));
        let n = self.node(of);
        let place = self.add(n);
        self.c.tys[place as usize] = t;
        self.set_aside(place);
        let kind = if change { Kind::RefMut } else { Kind::Ref };
        self.p.nodes[of as usize] = Node { kind: K::Ref, op: if change { PASS_MUT } else { 0 }, a: place, b: NONE, c: NONE, ..n };
        for &q in list {
            let p = self.p.pats[q as usize];
            let inner = self.add_pattern(p);
            self.p.pats[q as usize] = Pat { a: inner, b: 0, c: NONE, kind: P::Ref, flags: change as u8 * MUTABLE, ..p };
        }
        self.expr(of, Exp::None);
        self.tt.def(kind, t, 0)
    }

    // -------------------------------------------- Where patterns stand

    /// `let p = x` as a condition. Its variables stay in scope.
    pub(super) fn let_condition(&mut self, id: u32, n: Node) -> Tv {
        let t = self.taken(n.b, &[n.a]);
        self.takes(n.a, n.b, t);
        self.heavy = true;
        self.covers.push((id, t));
        BOOL
    }

    /// Does a value that is made for this pattern last as long as its variables? For rustc, not if only what follows `x @` refers to it.
    fn holds_on(&self, id: u32) -> bool {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        match p.kind {
            P::Bind => p.flags & (BY_REFERENCE | IMPLICIT) != 0,
            P::Ref => self.holds_on(p.a),
            P::Or | P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).any(|i| self.holds_on(self.p.extra[(p.a + first + i * step) as usize])),
            _ => false,
        }
    }

    /// `let p = x;`, perhaps with an `else`.
    pub(super) fn let_pattern(&mut self, id: u32, n: Node) {
        let [p, ty] = [0, 1].map(|k| self.p.extra[(n.a + k) as usize]);
        let written = self.written(n.op, ty);
        let t = match written {
            Some(w) => { let t = self.expr(n.b, Exp::Has(w)); self.coerce(n.b, t, w); w }
            // A place is only looked at, as far as the pattern does not move something out.
            None => self.taken(n.b, &[p]),
        };
        // Of what must fit in any case, `[a, b]` says that it is an array.
        let q = self.p.pats[p as usize];
        if n.c == NONE && q.kind == P::List && q.flags & BYTES == 0 && let open = self.res(t) && self.may_follow(open)
            && !self.p.extra[q.a as usize..(q.a + q.b) as usize].iter().any(|r| self.p.is_rest(*r)) {
            let array = { let elem = self.new_var(ANY); self.tt.def(Kind::Array, elem, q.b as u64) };
            self.unify(open, array);
        }
        let t = self.res(t);
        if t >= DEF && self.tt.holds(&self.tt.vars, t) { self.extend(n.b, LASTS) }
        let base = self.scope.len();
        let by_ref = std::mem::replace(&mut self.by_ref, false);
        self.must_fit = n.c == NONE;
        self.takes(p, n.b, t);
        self.must_fit = false;
        if self.by_ref && !matches!(self.node(n.b).kind, K::Path | K::Field | K::Index | K::Deref) { if self.holds_on(p) { self.p.nodes[id as usize].flags |= HELD } } else if self.by_ref {
            // `let ref r = *c.borrow();` is `let r = &*c.borrow();`.
            let mut of = n.b;
            while let node @ Node { kind: K::Field | K::Index | K::Deref, .. } = self.node(of) { of = if node.kind == K::Deref && node.op == LENT { node.b } else { node.a } }
            if of != n.b && self.node(of).kind == K::Ref { self.extend(of, LASTS) }
        }
        self.by_ref = by_ref;
        self.covers.push((id, t));
        let whole = self.p.pats[p as usize];
        for i in (0..self.p.pats.len()).rev() {
            let q = self.p.pats[i];
            if q.start < whole.start || q.end > whole.end { break }
            if q.kind == P::Wild { self.unlocked((q.start, q.end), self.c.pats[i].ty) }
        }
        if n.c == NONE { return }
        self.heavy = true;
        // The variables are not there in the `else`.
        let names = self.scope.split_off(base);
        let outer = std::mem::replace(&mut self.diverges, false);
        let r = self.expr(n.c, Exp::Has(NEVER));
        let r = self.res(r);
        let diverges = self.diverges || r == NEVER || is_var(r) && self.tt.vars.state(r) == ANY_NEVER && self.unify(r, NEVER);
        if !diverges && r != ERR {
            let end = self.node(n.c).end;
            self.report("missing-return", (end - 1, end), "this `else` must not go on: end it with `return`, `break`, `continue` or a panic".into(), None);
        }
        self.diverges = outer;
        self.scope.truncate(base);
        self.scope.extend(names);
    }

    pub(super) fn match_expr(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let list: Vec<u32> = (0..n.c).map(|i| self.p.extra[(n.b + 3 * i) as usize]).collect();
        let t = self.taken(n.a, &list);
        let want = match exp { Exp::Has(t) if !self.is_unknown(self.res(t)) => Some(t), _ => None };
        let branch_exp = match exp { Exp::Elem(_) | Exp::Like(_) => exp, _ => want.map_or(Exp::None, Exp::Has) };
        let mut ty = NEVER;
        let (mut all, mut some) = (true, false);
        let diverges = self.diverges;
        for i in 0..n.c {
            let [p, guard, body] = [0, 1, 2].map(|k| self.p.extra[(n.b + 3 * i + k) as usize]);
            let base = self.scope.len();
            self.guarded = guard != NONE;
            self.takes(p, n.a, t);
            (self.guarded, self.diverges) = (false, false);
            if guard != NONE {
                self.c.needs_flow |= self.node(guard).flags & ASG != 0;
                self.condition(guard)
            }
            self.diverges = false;
            let b = self.expr(body, branch_exp);
            all &= self.diverges;
            some |= b == NEVER;
            ty = self.branch(id, body, b, ty, want);
            self.scope.truncate(base);
        }
        // `match c { Ok(x) => x, Err(e) => return Err(e) }` is `c?`: nothing else needs to say what `x` is.
        if some && let open = self.res(ty) && self.is_open_var(open) { self.tt.vars.set(open, ANY_NEVER) }
        self.covers.push((id, t));
        self.heavy = true;
        self.diverges = diverges || all;
        if ty == NEVER { self.assumed(exp) } else { ty }
    }

    /// `x?`
    pub(super) fn attempt(&mut self, id: u32, n: Node) -> Tv {
        let t = self.expr(n.a, Exp::None);
        let t = self.res(t);
        (self.heavy, self.c.needs_flow, self.p.nodes[id as usize].b) = (true, true, NONE);
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        if self.is_const { self.report("unsupported", (n.start, n.end), "`?` is not supported in constants; use `match` instead".into(), None); return ERR }
        let (some, ok) = (self.tt.parts(t, Kind::Option).first().copied(), self.tt.parts(t, Kind::Result).to_vec());
        let Some(value) = some.or(ok.first().copied()) else {
            let is_cf = self.tt.as_struct(t).is_some_and(|s| crate::is_std(s.sym) && self.sigs.name(s.sym) == "ControlFlow");
            if is_cf { return self.attempt_flow(id, n, t) }
            self.report("bad-operator", (n.start, n.end), format!("`?` needs an `Option` or a `Result`, but this is a `{}`", self.show(t)), None);
            return ERR;
        };
        let mut ret = self.res(self.ret);
        if self.is_unknown(ret) {
            // Only a closure leaves that open.
            let parts: Vec<Tv> = (0..if some.is_some() { 1 } else { 2 }).map(|_| self.new_var(ANY)).collect();
            let whole = self.tt.compound(if some.is_some() { Kind::Option } else { Kind::Result }, &parts);
            self.unify(ret, whole);
            ret = whole;
        }
        let fits = self.tt.kind(ret) == self.tt.kind(t);
        if !fits && ret != ERR {
            let (what, gives) = if some.is_some() { ("an `Option`", "None") } else { ("a `Result`", "Err(..)") };
            let m = format!("`?` returns `{gives}` from the function, but this one returns `{}`, not {what}", self.show(ret));
            self.report("bad-try", (n.start, n.end), m, None);
        } else if let Some(&error) = ok.get(1) && ret != ERR {
            let want = self.tt.parts(ret, Kind::Result)[1];
            let differs = self.is_open(error) || self.is_open(want) || !self.tt.same(error, want);
            // Where the error is while it becomes the other one, declared here in case this is in a closure. A function with closures may be
            // checked again when more is known, and what they keep is named by the number of the variable: that must not depend on the types.
            if differs || !self.c.inner.is_empty() {
                self.p.nodes[id as usize].c = self.c.decls.len() as u32;
                self.c.decls.push(Decl { start: n.start, end: n.end, hash: HIDDEN, ty: error, mutable: false, init: true, mem: false, fixed: false });
            }
            // Only one `impl` may fit, as for `r.map_err(MyError::Io)?` where `MyError<T>` says nothing of `T`.
            if self.is_open(error) && !is_var(self.res(error)) { self.comes_from((n.start, n.end), error, want) }
            if differs { self.waits.push((Wait::Error(id, want), (n.start, n.end), error)) }
        }
        // `?` leaves the function otherwise, so nothing else needs to say what the value is.
        let open = self.res(value);
        if is_var(open) && self.tt.vars.state(open) == ANY { self.tt.vars.set(open, ANY_NEVER) }
        self.keep(id, t);
        value
    }
    /// What is known of the error `want` may say what the error `t`, which becomes it, is.
    fn comes_from(&mut self, at: (u32, u32), t: Tv, want: Tv) {
        if self.is_open(want) { return }
        let Some((of, _)) = crate::instance::std_item("From") else { return };
        let _ = self.tt.satisfy(&crate::traits::Want { is: crate::traits::Trait { of, args: vec![want, t] }, assoc: vec![], at, by: None, open: None }, 0);
    }
    /// The error of a `?` must be that of the function around it, or become it by `From`.
    pub(super) fn same_error(&mut self, id: u32, at: (u32, u32), t: Tv, want: Tv) {
        let (a, b) = (self.show(t), self.show(want));
        let of = crate::instance::std_item("From").map_or(SymId(0), |f| f.0);
        let is = |t: Tv| crate::traits::Trait { of, args: vec![want, t] };
        // Perhaps it can only come from one type of number; otherwise, it is what rustc takes one for
        // of which nothing is known.
        if self.is_int_var(self.res(t)) { self.comes_from(at, t, want) }
        if self.is_open(t) && !is_var(self.res(t)) { self.comes_from(at, t, want) }
        let t = self.res(t);
        let t = if self.is_int_var(t) { I32 } else if is_var(t) && self.is_float(t) { F64 } else { t };
        if self.is_open(t) || is_var(t) {
            return self.report("unknown-type", at, "the type of the error must be known here".into(), None);
        }
        if self.is_open(want) {
            return self.report("unknown-type", at, "the error that this closure returns must be known here; write its type, as in `|| -> Result<i32, String> { .. }`".into(), None);
        }
        if self.tt.same(t, want) { return }
        if !matches!(self.tt.attempt(|tt| tt.ask(&is(t), 0)), crate::traits::Answer::Yes(_)) {
            return self.report("missing-trait", at, format!("`?` cannot turn the error `{a}` into the `{b}` that this function returns, because there is no `impl From<{a}> for {b}`"), None);
        }
        let error = self.add(Node { kind: K::Path, op: 0, a: at.0, b: at.1, c: self.node(id).c, flags: 0, start: at.0, end: at.1, depth: 1 });
        self.c.tys[error as usize] = t;
        self.set_aside(error);
        let call = self.call_known("From::from", error, (id, iterate::HEAD));
        let made = self.expr(call, Exp::Has(want));
        self.coerce(call, made, want);
        self.p.nodes[id as usize].b = call;
        self.select();
    }
}
/// The name of a declared type.
fn type_name(t: &crate::Type) -> Option<&str> { match t { crate::Type::Named(n) => Some(n), crate::Type::Of(o) => Some(&o.name), _ => None } }
