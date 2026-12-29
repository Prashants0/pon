//! Tuples, enums, `Option` and `Result`: making them, and patterns that take them apart.
use super::*;
use crate::Form;

/// A variant of a type: its number, how it is written, and the range of its parts.
#[derive(Clone, Copy)]
pub(super) struct Way { pub ty: Tv, pub way: u32, form: Form, first: u32, count: u32 }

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
            parts.push(if t == NEVER { self.new_var(ANY_NEVER) } else { t });
        }
        self.made.push(id);
        self.tt.compound(Kind::Tuple, &parts)
    }

    /// `None`
    pub(super) fn nothing(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        self.made.push(id);
        let written = self.written(n.op, n.a);
        let of = written.or_else(|| self.wanted(exp, Kind::Option, 1).map(|w| w[0]));
        let of = match of { Some(t) => t, None => self.new_var(ANY) };
        self.tt.compound(Kind::Option, &[of])
    }

    /// The variant that a name stands for, or None if it is something else. After an error in its
    /// declaration, its type is ERR.
    fn way(&mut self, [qs, qe, s, e, _]: [u32; NAME], exp: Exp) -> Option<Way> {
        let name = self.p.src(s, e);
        if qe == 0 || matches!((self.p.src(qs, qe), name), (b"Option", b"Some" | b"None") | (b"Result", b"Ok" | b"Err")) {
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
        let q = std::str::from_utf8(self.p.src(qs, qe)).ok()?;
        let owner = if q == "Self" { self.p.owner? } else { q };
        let Some((_, Sig::Struct(sig))) = self.sigs.lookup(owner) else { return None };
        let way = sig.variants.as_ref()?.iter().position(|v| v.name.as_bytes() == name)?;
        let form = sig.variants.as_ref()?[way].form;
        let ty = self.qualifier((qs, qe)).unwrap_or(ERR);
        let (first, count) = self.tt.as_struct(ty).map_or((0, 0), |s| { let v = &self.tt.variants_of(s)[way]; (v.first, v.count) });
        Some(Way { ty, way: way as u32, form, first, count })
    }
    /// The type of a part of a struct, enum, tuple or the like.
    pub(super) fn part_type(&self, t: Tv, i: u32) -> Tv {
        if let Some(s) = self.tt.as_struct(t) { return self.tt.fields_of(s).get(i as usize).map_or(ERR, |f| f.ty) }
        self.tt.get(t).and_then(|d| self.tt.parts_of(d).get(i as usize).copied()).unwrap_or(ERR)
    }

    /// `Some(x)` or `Type::Name(x)`, if the call `n` is one.
    pub(super) fn variant_call(&mut self, id: u32, n: Node, name: [u32; NAME], exp: Exp) -> Option<Tv> {
        let given = if n.op == BIG_TY { self.written(n.op, self.p.extra[(n.b + n.c) as usize]) } else { None };
        let w = self.way(name, given.map_or(exp, Exp::Has))?;
        let at = (name[2], name[3]);
        let shown = self.text(if name[1] != 0 { (name[0], name[3]) } else { at });
        let right = w.ty != ERR && w.form == Form::Tuple && w.count == n.c;
        if w.ty != ERR && w.form != Form::Tuple {
            let how = if w.form == Form::Plain { "has no values; leave out the `(..)`" } else { "has named fields; write them in braces, as in `{ name: value }`" };
            self.report("wrong-variant", at, format!("`{shown}` {how}"), None);
        } else if w.ty != ERR && !right { self.wrong_count(at, w.count as usize, n.c) }
        for i in 0..n.c {
            let a = self.p.extra[(n.b + i) as usize];
            if !right { self.any(a, Exp::None); continue }
            let want = self.part_type(w.ty, w.first + i);
            let t = self.expr(a, Exp::Has(want));
            self.coerce(a, t, want);
        }
        if !right { return Some(if w.form == Form::Tuple { w.ty } else { ERR }) }
        self.made.push(id);
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.a, node.b, node.c) = (K::Variant, n.b, n.c, w.way);
        Some(w.ty)
    }
    /// `Type::Name`, if that is a variant.
    pub(super) fn variant_name(&mut self, id: u32, n: Node, name: [u32; NAME]) -> Option<Tv> {
        let w = self.way(name, Exp::None)?;
        if w.ty == ERR { return Some(ERR) }
        if w.form != Form::Plain {
            let m = format!("`{}` needs its values, as in `{0}{}`", self.text((n.start, n.end)), if w.form == Form::Tuple { "(..)" } else { " { .. }" });
            self.report("wrong-variant", (n.start, n.end), m, None);
            return Some(ERR);
        }
        let node = &mut self.p.nodes[id as usize];
        (node.kind, node.a, node.b, node.c) = (K::Variant, 0, 0, w.way);
        self.made.push(id);
        Some(w.ty)
    }

    /// The type that a literal or pattern with braces names, its variant or NONE, and the range
    /// of its fields.
    pub(super) fn braces_of(&mut self, name: [u32; NAME]) -> (Tv, u32, u32, u32) {
        if name[1] != 0 {
            if let Some(w) = self.way(name, Exp::None) { return (w.ty, w.way, w.first, w.count) }
            let at = (name[0], name[3]);
            if let Some(t) = self.qualifier((name[0], name[1])) { self.no_variant(t, (name[2], name[3]), at) }
            return (ERR, NONE, 0, 0);
        }
        let at = (name[2], name[3]);
        let t = self.qualifier(at).unwrap_or(ERR);
        let Some(s) = self.tt.as_struct(t) else { return (ERR, NONE, 0, 0) };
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
        if p.kind == P::Path {
            let name = self.name_before(p.a);
            match self.way(name, Exp::Has(self.innermost(t))) {
                Some(w) => return self.variant_pattern(id, p, w, t, mode, names),
                None if name[1] != 0 => value = self.constant_node(K::Long, at, [p.a - NAME as u32, 0, 0]),
                None => { self.report("unknown-variant", at, format!("`{}` is no variant or constant", self.text(at)), None); return self.no_pattern(id) }
            }
        }
        if p.kind == P::Value || value != NONE {
            let named = matches!(self.node(value).kind, K::Path | K::Long);
            let have = self.expr(value, Exp::None);
            let have = self.res(have);
            // Only a constant with a name, or a text, is compared as what it is.
            let refs = if named || have == REF_STR { 0 } else { self.look_through(&mut t, &mut mode) };
            if have != ERR && t != ERR && !matches!(self.node(value).kind, K::Const | K::Str | K::Lit | K::Float | K::Char | K::Bool | K::Neg) {
                self.report("unsupported", at, "only a constant can stand here".into(), None);
            } else if !self.unify(have, t) { self.pattern_mismatch(at, have, t) }
            if self.node(value).kind == K::Const && have == F64 && f64::from_bits(self.bits(value)).is_nan() {
                self.report("bad-pattern", at, "NaN is not equal to anything, so this never fits; use `.is_nan()`".into(), None);
            }
            let q = &mut self.p.pats[id as usize];
            (q.kind, q.a) = (P::Value, value);
            self.c.pats[id as usize] = Taken { ty: have, refs };
            return;
        }
        match p.kind {
            P::Wild | P::Rest => self.c.pats[id as usize] = Taken { ty: t, refs: 0 },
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
                        self.report("unsupported", self.span(e), "only a constant can stand here".into(), None);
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
            P::Variant => {
                let name = self.name_before(p.a);
                let Some(w) = self.way(name, Exp::Has(self.innermost(t))) else {
                    if name[1] != 0 { if let Some(t) = self.qualifier((name[0], name[1])) { self.no_variant(t, (name[2], name[3]), at) } } else {
                        self.report("unknown-variant", (name[2], name[3]), format!("there is no variant `{}`; write `Type::{0}`", self.text((name[2], name[3]))), None);
                    }
                    let list: Vec<u32> = self.p.extra[p.a as usize..(p.a + p.b) as usize].to_vec();
                    for q in list { self.pat(q, ERR, mode, names) }
                    return self.no_pattern(id);
                };
                self.variant_pattern(id, p, w, t, mode, names)
            }
            P::Struct => {
                let refs = self.look_through(&mut t, &mut mode);
                let name = self.name_before(p.a);
                let (ty, way, first, count) = self.braces_of(name);
                if ty != ERR && !self.unify(ty, t) { self.pattern_mismatch(at, ty, t) }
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
                    let missing: Vec<String> = s.iter().zip(&seen).filter(|f| !f.1).map(|f| format!("`{}`", f.0.name)).collect();
                    let m = format!("the pattern leaves out {}; name it, or write `..` at the end", missing.join(", "));
                    let before = self.p.src(p.start, p.end - 1).trim_ascii_end();
                    let text = match before.last() { Some(b'{') => " .. ", Some(b',') => " ..", _ => ", .." };
                    self.report("missing-field", at, m, Some(insert(p.start + before.len() as u32, text, "leave out the rest")));
                }
            }
            P::Bind | P::Value | P::Path => {}
        }
    }
    /// The number of the field with this name, of those of a variant.
    pub(super) fn field_number(&self, t: Tv, at: (u32, u32), first: u32, count: u32) -> Option<u32> {
        let s = self.tt.as_struct(t)?;
        let name = self.p.src(at.0, at.1);
        self.tt.fields_of(s)[first as usize..][..count as usize].iter().position(|f| f.name.as_bytes() == name).map(|k| k as u32)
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
        let q = &mut self.p.pats[id as usize];
        (q.kind, q.c) = (P::Variant, w.way);
        if form == Form::Plain { q.b = 0 }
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
        if self.sigs.any_consts() && let Some((_, Sig::Const(_))) = self.sigs.lookup_hashed(self.p.src(s, e), hash) {
            if p.flags != 0 || sub != NONE {
                self.report("reserved-name", (s, e), format!("`{}` is a constant, so a variable cannot have this name", self.text((s, e))), None);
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
        let mut how = mode;
        if p.flags & (BY_REFERENCE | MUTABLE) != 0 {
            if mode != Mode::Move {
                let m = "this value is already looked at through a reference, so names are bound as references; leave out the `ref` or `mut` here";
                self.report("bad-pattern", (p.start, p.end), m.into(), Some(crate::Fix { description: "leave it out".into(), start: p.start, end: s, replacement: String::new() }));
                t = ERR;
            } else if p.flags & BY_REFERENCE != 0 { how = if p.flags & MUTABLE != 0 { Mode::RefMut } else { Mode::Ref } }
        }
        let mut ty = t;
        if how != Mode::Move && t != ERR {
            if self.tt.is_ref(t) {
                let m = format!("`{}` would be a reference to a reference here, which is not supported; match on the value itself, without a `&` or `ref`", self.text((s, e)));
                self.report("unsupported", (p.start, p.end), m, None);
                ty = ERR;
            } else {
                if how == Mode::RefMut && self.behind_and {
                    self.report("immutable-reference", (p.start, p.end), "this is behind a `&`, so it cannot be changed; leave out the `mut`".into(), None);
                }
                if how == Mode::RefMut { self.changed((p.start, p.end), t) }
                ty = self.tt.def(if how == Mode::Ref { Kind::Ref } else { Kind::RefMut }, t, 0);
            }
            self.c.needs_flow = true;
        } else if how == Mode::Move { self.c.needs_flow |= !self.tt.is_copy(&self.c.vars, t) }
        if how != mode { self.by_ref = true }
        self.p.pats[id as usize].flags |= if mode != Mode::Move { IMPLICIT } else { 0 };
        let same = |c: &Self, d: u32| { let d = &c.c.decls[d as usize]; d.hash == hash && c.p.src(d.start, d.end) == c.p.src(s, e) };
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
        if sub != NONE {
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
            let is_ref = self.tt.is_ref(ty);
            // A reference that was in the value already has an address.
            address |= is_ref;
            keeps |= ty >= DEF && self.tt.holds(&self.c.vars, ty) && !(fixed && !is_ref);
            self.c.decls[d].fixed = fixed && !is_ref;
            self.owning |= self.tt.owns(&self.c.vars, ty);
        }
        if keeps { (self.c.keeps, self.c.needs_flow) = (true, true) }
        if address { self.fix_address(of) }
    }

    /// The value that a pattern takes apart: its type, which may be that of a place.
    fn taken(&mut self, of: u32) -> Tv {
        let t = self.any(of, Exp::None);
        let t = self.res(t);
        if t >= DEF && self.tt.is_unsized(t) {
            // Rust has it, but there is nothing to match on.
            return self.unsized_value(of, t, Exp::None);
        }
        if t == NEVER { self.new_var(ANY_NEVER) } else { t }
    }

    // -------------------------------------------- Where patterns stand

    /// `let p = x` as a condition. Its variables stay in scope.
    pub(super) fn let_condition(&mut self, id: u32, n: Node) -> Tv {
        let t = self.taken(n.b);
        self.takes(n.a, n.b, t);
        self.heavy = true;
        self.covers.push((id, t));
        BOOL
    }

    /// `let p = x;`, perhaps with an `else`.
    pub(super) fn let_pattern(&mut self, id: u32, n: Node) {
        let [p, ty] = [0, 1].map(|k| self.p.extra[(n.a + k) as usize]);
        let written = self.written(n.op, ty);
        let t = match written {
            Some(w) => { let t = self.expr(n.b, Exp::Has(w)); self.coerce(n.b, t, w); w }
            // A place is only looked at, as far as the pattern does not move something out.
            None => self.taken(n.b),
        };
        if t >= DEF && self.tt.holds(&self.c.vars, t) { self.extend(n.b, true) }
        let base = self.scope.len();
        let by_ref = std::mem::replace(&mut self.by_ref, false);
        self.takes(p, n.b, t);
        if self.by_ref && !matches!(self.node(n.b).kind, K::Path | K::Field | K::Index | K::Deref) { self.p.nodes[id as usize].flags |= HELD }
        self.by_ref = by_ref;
        self.covers.push((id, t));
        if n.c == NONE { return }
        self.heavy = true;
        // The variables are not there in the `else`.
        let names = self.scope.split_off(base);
        let outer = std::mem::replace(&mut self.diverges, false);
        let r = self.expr(n.c, Exp::Has(NEVER));
        if !self.diverges && self.res(r) != ERR {
            let end = self.node(n.c).end;
            self.report("missing-return", (end - 1, end), "this `else` must not go on: end it with `return`, `break`, `continue` or a panic".into(), None);
        }
        self.diverges = outer;
        self.scope.truncate(base);
        self.scope.extend(names);
    }

    pub(super) fn match_expr(&mut self, id: u32, n: Node, exp: Exp) -> Tv {
        let t = self.taken(n.a);
        let want = match exp { Exp::Has(t) if !self.is_unknown(self.res(t)) => Some(t), _ => None };
        let branch_exp = match exp { Exp::Elem(_) => exp, _ => want.map_or(Exp::None, Exp::Has) };
        let mut ty = NEVER;
        let mut all = true;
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
            ty = self.branch(body, b, ty, want);
            self.scope.truncate(base);
        }
        self.covers.push((id, t));
        self.heavy = true;
        self.diverges = diverges || all;
        if ty == NEVER { self.assumed(exp) } else { ty }
    }

    /// `x?`
    pub(super) fn attempt(&mut self, id: u32, n: Node) -> Tv {
        let t = self.expr(n.a, Exp::None);
        let t = self.res(t);
        (self.heavy, self.c.needs_flow) = (true, true);
        if t == ERR { return ERR }
        if t == NEVER || self.is_unknown(t) { self.unknown_type(n.a); return ERR }
        if self.is_const { self.report("unsupported", (n.start, n.end), "`?` is not supported in constants".into(), None); return ERR }
        let (some, ok) = (self.tt.parts(t, Kind::Option).first().copied(), self.tt.parts(t, Kind::Result).to_vec());
        let Some(value) = some.or(ok.first().copied()) else {
            self.report("bad-operator", (n.start, n.end), format!("`?` needs an `Option` or a `Result`, but this is a `{}`", self.show(t)), None);
            return ERR;
        };
        let ret = self.res(self.ret);
        let fits = self.tt.kind(ret) == self.tt.kind(t);
        if !fits && ret != ERR {
            let (what, gives) = if some.is_some() { ("an `Option`", "None") } else { ("a `Result`", "Err(..)") };
            let m = format!("`?` returns `{gives}` from the function, but this one returns `{}`, not {what}", self.show(ret));
            self.report("bad-try", (n.start, n.end), m, None);
        } else if let Some(&error) = ok.get(1) && ret != ERR {
            let want = self.tt.parts(ret, Kind::Result)[1];
            self.waits.push((Wait::Error(want), (n.start, n.end), error));
        }
        // `?` leaves the function otherwise, so nothing else needs to say what the value is.
        let open = self.res(value);
        if is_var(open) && self.c.vars.state(open) == ANY { self.c.vars.set(open, ANY_NEVER) }
        self.keep(id, t);
        value
    }
    /// The errors of a `?` and of the function around it must be the same.
    pub(super) fn same_error(&mut self, at: (u32, u32), t: Tv, want: Tv) {
        let (a, b) = (self.show(t), self.show(want));
        // What rustc takes a number for of which nothing is known.
        let t = self.res(t);
        let t = if self.is_int_var(t) { I32 } else if is_var(t) && self.is_float(t) { F64 } else { t };
        if self.is_open(t) || is_var(t) {
            return self.report("unknown-type", at, "the type of the error must be known here".into(), None);
        }
        if self.unify(t, want) { return }
        self.report("unsupported", at, format!("`?` cannot turn the error `{a}` into the `{b}` that this function returns; match on it, and make one yourself"), None);
    }
}
