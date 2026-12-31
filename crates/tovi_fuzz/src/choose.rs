//! The part of the generator for enums, `Option`, `Result`, tuples and patterns.
//!
//! The arms of a `match` are made by dividing up everything the value may be, so together they
//! leave nothing out. Then a few more are put between them, mostly with guards.
use super::*;

const ENUMS: [&str; 10] = ["E", "Shape", "Op_", "Token", "Expr", "State", "Kind", "Cmd", "Dir", "Msg"];
pub const VARIANTS: [&str; 18] = ["A", "B", "C", "Num", "Add", "Neg", "Empty", "Text", "List", "Pair", "Leaf", "Node", "On", "Off", "None", "Some", "Vec", "String"];
const PARSE: [(Ty, &str); 15] = [
    (Ty::I32, "parse::<i32>"), (Ty::U32, "parse::<u32>"), (Ty::I64, "parse::<i64>"), (Ty::U64, "parse::<u64>"), (Ty::Usize, "parse::<usize>"), (Ty::Isize, "parse::<isize>"),
    (Ty::I8, "parse::<i8>"), (Ty::U8, "parse::<u8>"), (Ty::I16, "parse::<i16>"), (Ty::U16, "parse::<u16>"), (Ty::F64, "parse::<f64>"), (Ty::Bool, "parse::<bool>"), (Ty::F32, "parse::<f32>"),
    (Ty::I128, "parse::<i128>"), (Ty::U128, "parse::<u128>"),
];

/// Whether an enum holds more of its own kind.
pub fn nested(p: &Prog, id: u32) -> bool {
    p.get(id).is_some_and(|s| s.all_fields().any(|f| f.ty == vec_of(Ty::S(id))))
}

pub fn new_enum(r: &mut Rng, p: &mut Prog) -> Struct {
    let id = p.id();
    let name = fresh_name(r, &ENUMS, |n| p.structs.iter().any(|s| s.name == n));
    let n = [1, 2, 2, 3, 3, 3, 4, 4, 5, 6, 8, 12][r.below(12)];
    let (plain, own) = (r.chance(25), n > 1 && r.chance(25));
    let numbers = plain && r.chance(60);
    let mut last = -(r.below(6) as i64);
    let mut s = Struct { id, name, fields: vec![], variants: vec![], derives: Derives::default(), key: r.next() as u32 };
    for i in 0..n {
        let shape = if plain || own && i == 0 { Shape::Plain } else { [Shape::Plain, Shape::Tuple, Shape::Named][r.weighted(&[35, 45, 20])] };
        let mut v = new_variant(r, p, &s, shape);
        if own && !v.fields.is_empty() && (i == 1 || r.chance(35)) {
            v.fields[0].ty = vec_of(Ty::S(id));
        }
        if numbers && r.chance(50) {
            last += 1 + r.below(20) as i64;
            v.number = Some(last);
        } else if numbers && i > 0 {
            last += 1;
        } else {
            last = 0;
        }
        s.variants.push(v);
    }
    s.derives = derives(r, p, &s);
    s
}
pub fn new_variant(r: &mut Rng, p: &mut Prog, s: &Struct, shape: Shape) -> Variant {
    let name = fresh_name(r, &VARIANTS, |n| s.variants.iter().any(|v| v.name == n));
    let mut fields: Vec<Field> = vec![];
    for i in 0..if shape == Shape::Plain { 0 } else { [1, 1, 1, 2, 2, 3][r.below(6)] } {
        // An enum that others know already could come to hold itself.
        let small = |t: &Ty| !(p.get(s.id).is_some() && t.named()) && p.scalars(*t).0 + p.scalars(*t).1 <= 8 && p.debug(*t);
        let ty = any_type(r, p, 35).filter(small).unwrap_or_else(|| scalar_type(r));
        let name = if shape == Shape::Named { fresh_name(r, &FIELDS, |n| fields.iter().any(|f| f.name == n)) } else { i.to_string() };
        fields.push(Field { id: p.id(), name, ty, public: false });
    }
    Variant { id: p.id(), name, shape, fields, number: None }
}
/// Types that nobody declares.
pub fn new_made(r: &mut Rng, p: &Prog) -> Ty {
    let mut part = |pct| any_type(r, p, pct).filter(|t| p.scalars(*t).0 + p.scalars(*t).1 <= 6).unwrap_or_else(|| scalar_type(r));
    let (x, y, z) = (part(35), part(25), part(10));
    match r.below(10) {
        0..4 => option(x),
        4..7 => result(x, error(r, p)),
        7 | 8 => tuple(if r.chance(70) { vec![x, y] } else { vec![x, y, z] }),
        _ => *r.pick(&[result(Ty::I32, Ty::Fail(0)), result(Ty::F64, Ty::Fail(1)), result(Ty::F32, Ty::Fail(1)), result(Ty::Bool, Ty::Fail(2)), result(Ty::Usize, Ty::Usize), option(tuple(vec![Ty::Text; 2])), tuple(vec![Ty::U8, Ty::Bool])]),
    }
}
fn error(r: &mut Rng, p: &Prog) -> Ty {
    let e: Vec<Ty> = p.structs.iter().filter(|s| !s.variants.is_empty()).map(|s| Ty::S(s.id)).collect();
    if r.chance(35) && !e.is_empty() { *r.pick(&e) } else { *r.pick(&[Ty::Str, Ty::Str, Ty::Text, Ty::Text, Ty::I32, Ty::U8]) }
}
/// One of the forms a value may have, seldom one with more of its own kind.
pub fn form(r: &mut Rng, p: &Prog, ty: Ty) -> (u32, Vec<(u32, Ty)>) {
    let mut all = p.choices(ty);
    if let Ty::S(id) = ty {
        if nested(p, id) && r.chance(70) {
            all.retain(|c| c.1.iter().all(|f| f.1 != vec_of(ty)));
        }
    }
    let k = match ty {
        Ty::O(_) => r.chance(72) as usize,
        Ty::Re(_) => r.chance(35) as usize,
        _ => r.below(all.len()),
    };
    all.swap_remove(k)
}
/// What `parse` says of text that is no number.
pub fn failure(k: u8) -> Expr {
    let (_, name) = PARSE[[0, 10, 11][k as usize]];
    Expr::Meth("unwrap_err", vec![Expr::Meth(name, vec![Expr::Text(["", "x", "1x", "-"][k as usize].into(), 0)])])
}
fn has_default(t: Ty) -> bool {
    match t {
        Ty::T(t) => t.iter().all(|t| has_default(*t)),
        Ty::S(_) | Ty::A(_) | Ty::Re(_) | Ty::Fail(_) | Ty::R(_) => false,
        _ => true,
    }
}
fn meth(name: &'static str, v: Vec<Expr>) -> Expr {
    Expr::Meth(name, v)
}
fn whole(v: i128, ty: Ty) -> Expr {
    let e = num(v.unsigned_abs(), ty);
    if v < 0 { Expr::Neg(b(e)) } else { e }
}
/// The same pattern without names.
fn quiet(mut p: Pat) -> Pat {
    p.walk(&mut |p| {
        while let Pat::Bind { sub, .. } = p {
            *p = sub.take().map_or(Pat::Wild, |p| *p);
        }
    });
    p
}

/// A guard runs again for every alternative of `|` that fits, so with those it may not do anything.
fn once(p: &Pat, guard: Option<Expr>) -> Option<Expr> {
    let mut or = false;
    p.clone().walk(&mut |p| or |= matches!(p, Pat::Or(_)));
    guard.filter(|g| !or || !has_effect(g))
}

/// How a pattern sees what it looks at.
#[derive(Clone)]
pub(super) struct Look {
    /// Where that is, if it has a place that names may borrow or move parts of.
    at: Option<Path>,
    /// What the names become, from `from` steps inside.
    by: Mode,
    from: usize,
    /// Without a place: whether parts may be taken, and what references to them borrow.
    own: bool,
    pub(super) loans: Vec<(Path, bool)>,
    /// It is gone after the `match`.
    temp: bool,
    /// The place was not worked out for writing, or the variable that refers to it stays what it is.
    read: bool,
}
/// A name in a pattern.
pub(super) struct Name {
    v: Var,
    ty: Ty,
    mutable: bool,
    loans: Vec<(Path, bool)>,
    moved: Option<Path>,
    temp: bool,
}
type Case = (Pat, Vec<Name>);
type Names = Vec<Name>;

impl Gen<'_> {
    fn new_name(&mut self, names: &Names) -> Var {
        loop {
            let v = self.name();
            if names.iter().all(|n| n.v != v) {
                return v;
            }
        }
    }
    /// A name for this part, or `_`.
    fn bind(&mut self, l: &Look, way: &[Step], t: Ty, names: &mut Names) -> Pat {
        if t == Ty::Unit || self.r.chance(22) || l.by != Mode::Val && way.len() < l.from || l.by == Mode::Mut && l.read && way.is_empty() {
            return Pat::Wild;
        }
        let v = self.new_name(names);
        let mut n = Name { v, ty: t, mutable: false, loans: l.loans.clone(), moved: None, temp: l.temp };
        let (mut mode, mut word) = (l.by, false);
        if l.by == Mode::Val {
            let at = l.at.as_ref().map(|a| (a.0, [&a.1[..], way].concat()));
            let copy = self.p.copy(t);
            let takes = at.as_ref().map_or(l.own, |a| self.allowed(a, Use::Move));
            if copy && (t == Ty::Text || self.r.chance(85)) || !copy && takes && self.r.chance(if at.is_none() { 90 } else { 65 }) {
                n.mutable = self.r.chance(20);
                (n.loans, n.temp) = (vec![], false);
                n.moved = at.filter(|_| !copy);
            } else {
                // Tovi refuses references to references, and what is kept may not refer to a temporary value.
                if t == Ty::Text || at.is_none() && l.own && !l.temp {
                    return Pat::Wild;
                }
                word = true;
                mode = Mode::Ref;
                if let Some(a) = at {
                    if !l.read && !t.refers() && self.r.chance(40) && self.allowed(&a, Use::BorrowMut) {
                        mode = Mode::Mut;
                    }
                    n.loans = self.scope[a.0].loans.clone();
                    n.loans.push((a, mode.writes()));
                    n.temp = false;
                }
            }
        } else if (t == Ty::Text) != (l.by == Mode::Str) || l.by == Mode::Mut && t.refers() {
            return Pat::Wild;
        }
        n.ty = refer(t, mode);
        let p = Pat::Bind { v, mode: if mode == Mode::Str { Mode::Val } else { mode }, word, mutable: n.mutable, sub: None };
        names.push(n);
        p
    }
    /// A number that patterns like.
    fn edge(&mut self, t: Ty) -> i128 {
        match self.r.below(10) {
            0..6 => self.r.below(12) as i128,
            6 => t.max() - self.r.below(2) as i128,
            7 => t.min() + self.r.below(2) as i128,
            8 if t.signed() => -(1 + self.r.below(9) as i128),
            _ => 10 * (1 + self.r.below(9)) as i128,
        }
    }
    fn range(&mut self, lo: i128, hi: i128, t: Ty) -> Pat {
        let side = |g: &mut Self, v| Some(b(if t == Ty::Char { Expr::Char(char::from_u32(v as u32).unwrap(), 0) } else if v == t.max() && g.r.chance(50) { Expr::Known(t, 0) } else { whole(v, t) }));
        let (open, top) = (if t == Ty::Char { 0 } else { t.min() }, if t == Ty::Char { char::MAX as i128 } else { t.max() });
        // No number is the last one of these.
        let endless = matches!(t, Ty::Usize | Ty::Isize | Ty::U128);
        let x = if lo == open && (self.r.chance(60) || t == Ty::Isize) { None } else { side(self, lo) };
        if endless && hi == top && x.is_none() {
            return Pat::Wild;
        }
        match self.r.below(3) {
            _ if endless && hi == top => Pat::Range(x, None, false),
            0 if hi == top && x.is_some() => Pat::Range(x, None, false),
            1 if hi < top && hi != 0xd7ff => Pat::Range(x, side(self, hi + 1), false),
            _ => Pat::Range(x, side(self, hi), true),
        }
    }
    /// A pattern for a value without parts.
    /// Constants and text do not look through a reference, `far`, by themselves.
    fn plain(&mut self, t: Ty, far: bool) -> Pat {
        if far && t == Ty::Text {
            return Pat::Wild;
        }
        let c: Vec<u32> = self.p.consts.iter().filter(|c| c.ty == t && !t.is_float()).map(|c| c.id).collect();
        if !far && !c.is_empty() && self.r.chance(15) {
            return Pat::Const(*self.r.pick(&c));
        }
        if t.is_int() && self.r.chance(35) {
            let (x, y) = (self.edge(t), self.edge(t));
            return self.range(x.min(y), x.max(y), t);
        }
        match t {
            Ty::Char if self.r.chance(35) => {
                let (x, y) = *self.r.pick(&[('a', 'z'), ('0', '9'), ('A', 'F'), (' ', '~'), ('\u{80}', char::MAX), ('\0', 'a')]);
                self.range(x as i128, y as i128, t)
            }
            Ty::Bool | Ty::Char | Ty::Text => Pat::Lit(b(literal(self.r, t))),
            t if t.is_int() => Pat::Lit(b(if self.r.chance(75) { whole(self.edge(t), t) } else { literal(self.r, t) })),
            _ => Pat::Wild,
        }
    }
    /// Put a pattern together. Parts without a name may be left out.
    fn form_of(&mut self, id: u32, mut parts: Vec<(u32, Pat)>) -> Pat {
        if id == 0 {
            return Pat::Tuple(parts.into_iter().map(|p| p.1).collect());
        }
        if self.r.chance(50) {
            parts.retain(|p| p.1 != Pat::Wild || p.0 == INNER);
        }
        Pat::Parts(id, parts)
    }
    /// A pattern that not every value fits.
    fn test(&mut self, l: &Look, way: &[Step], t: Ty, d: u32, names: &mut Names) -> Pat {
        let all = self.p.choices(t);
        let far = matches!(l.by, Mode::Ref | Mode::Mut) && way.len() == l.from;
        if l.by == Mode::Ref && way.len() == l.from && !l.temp && self.r.chance(15) {
            // From here on nothing becomes a reference by itself.
            let l = Look { by: Mode::Val, from: 0, own: false, at: None, ..l.clone() };
            return Pat::Ref(b(self.test(&l, way, t, d, names)));
        }
        if d > 0 && self.r.chance(10) {
            let sub = quiet(self.test(l, way, t, d - 1, &mut vec![]));
            let mut p = self.bind(l, way, t, names);
            return if let Pat::Bind { sub: to, .. } = &mut p {
                *to = Some(b(sub));
                p
            } else {
                sub
            };
        }
        if d > 0 && self.r.chance(15) {
            if let Some(p) = self.same_part(l, way, t, names) {
                return p;
            }
            let n = 2 + self.r.below(2);
            return Pat::Or((0..n).map(|_| quiet(self.test(l, way, t, d - 1, &mut vec![]))).collect());
        }
        if all.is_empty() {
            let p = self.plain(t, far);
            return if p == Pat::Wild { self.bind(l, way, t, names) } else { p };
        }
        let (id, fields) = form(self.r, self.p, t);
        let mut parts = vec![];
        for (f, ty) in fields {
            let way = [way, &[Step::Field(f)]].concat();
            let p = if d > 0 && self.r.chance(45) { self.test(l, &way, ty, d - 1, names) } else { self.bind(l, &way, ty, names) };
            parts.push((f, p));
        }
        self.form_of(id, parts)
    }
    /// `A(x, _) | B(x)`
    fn same_part(&mut self, l: &Look, way: &[Step], t: Ty, names: &mut Names) -> Option<Pat> {
        let all = self.p.choices(t);
        let parts: Vec<(u32, Ty)> = all.iter().flat_map(|c| c.1.clone()).collect();
        if all.len() < 2 || parts.len() < 2 {
            return None;
        }
        let want = self.r.pick(&parts).1;
        let mut out: Vec<Pat> = vec![];
        let mut one: Option<(Pat, Name)> = None;
        for (id, fields) in all {
            let Some(k) = fields.iter().position(|f| f.1 == want) else { continue };
            let mut now = vec![];
            let p = self.bind(l, &[way, &[Step::Field(fields[k].0)]].concat(), want, &mut now);
            let Some(n) = now.pop() else { continue };
            let p = match (&mut one, p) {
                (None, p) => {
                    if names.iter().any(|x| x.v == n.v) {
                        continue;
                    }
                    one = Some((p.clone(), n));
                    p
                }
                (Some((Pat::Bind { v, mode, word, mutable, .. }, all)), Pat::Bind { mode: m, word: w, .. }) if *mode == m && *word == w && all.moved.is_none() && n.moved.is_none() => {
                    all.loans.extend(n.loans);
                    Pat::Bind { v: *v, mode: m, word: w, mutable: *mutable, sub: None }
                }
                _ => continue,
            };
            let parts = fields.iter().enumerate().map(|(i, f)| (f.0, if i == k { p.clone() } else { Pat::Wild })).collect();
            out.push(self.form_of(id, parts));
        }
        names.extend(one.map(|x| x.1));
        match out.len() {
            0 => None,
            1 => out.pop(),
            _ => Some(Pat::Or(out)),
        }
    }
    /// Patterns that every value fits one of.
    fn cover(&mut self, l: &Look, way: &[Step], t: Ty, d: u32) -> Vec<Case> {
        let rest = |g: &mut Self| {
            let mut names = vec![];
            (g.bind(l, way, t, &mut names), names)
        };
        let far = matches!(l.by, Mode::Ref | Mode::Mut) && way.len() == l.from;
        if d == 0 || self.r.chance(8) {
            return vec![rest(self)];
        }
        let mut out: Vec<Case> = vec![];
        let mut all = self.p.choices(t);
        if all.is_empty() {
            // The numbers here end at `i128::MAX`, those of `u128` do not.
            if t.is_int() && t != Ty::U128 && self.r.chance(50) {
                let mut cuts: Vec<i128> = (0..1 + self.r.below(3)).map(|_| self.edge(t)).filter(|c| *c < t.max()).collect();
                cuts.sort();
                cuts.dedup();
                let mut lo = t.min();
                for hi in cuts.into_iter().chain([t.max()]) {
                    out.push((self.range(lo, hi, t), vec![]));
                    lo = hi.wrapping_add(1);
                }
                self.r.shuffle(&mut out);
                return out;
            }
            if t == Ty::Bool {
                let x = self.r.chance(50);
                out.push((Pat::Lit(b(Expr::Bool(x))), vec![]));
                if self.r.chance(70) {
                    out.push((Pat::Lit(b(Expr::Bool(!x))), vec![]));
                    return out;
                }
            } else {
                for _ in 0..self.r.below(4) {
                    let p = self.plain(t, far);
                    out.push((p, vec![]));
                }
            }
            out.push(rest(self));
            return out;
        }
        self.r.shuffle(&mut all);
        let mut open = false;
        if all.len() > 2 && self.r.chance(35) || all.len() > 6 {
            all.truncate(1 + self.r.below(all.len().min(6) - 1));
            open = true;
        }
        if all.len() > 2 && self.r.chance(25) {
            // Several in one arm.
            let some = all.split_off(all.len() - 2);
            let p = some.into_iter().map(|(id, f)| self.form_of(id, f.into_iter().map(|f| (f.0, Pat::Wild)).collect())).collect();
            out.push((Pat::Or(p), vec![]));
        }
        for (id, fields) in all {
            let k = if d > 1 && !fields.is_empty() && self.r.chance(45) { self.r.below(fields.len()) } else { usize::MAX };
            let first = match fields.get(k) {
                Some((f, ty)) => self.cover(l, &[way, &[Step::Field(*f)]].concat(), *ty, d - 1),
                None => vec![(Pat::Wild, vec![])],
            };
            for (p, mut names) in first {
                let mut p = Some(p);
                let parts = fields.iter().enumerate().map(|(i, (f, ty))| (*f, if i == k { p.take().unwrap() } else { self.bind(l, &[way, &[Step::Field(*f)]].concat(), *ty, &mut names) })).collect();
                let p = self.form_of(id, parts);
                out.push((p, names));
            }
        }
        if out.len() > 8 {
            out.truncate(7);
            open = true;
        }
        if open {
            out.push(rest(self));
        }
        out
    }
    /// A pattern that every value fits.
    fn split(&mut self, l: &Look, way: &[Step], t: Ty, d: u32, names: &mut Names) -> Pat {
        let mut all = self.p.choices(t);
        if d == 0 || all.len() != 1 {
            return self.bind(l, way, t, names);
        }
        let (id, fields) = all.pop().unwrap();
        let parts = fields.into_iter().map(|(f, ty)| (f, self.split(l, &[way, &[Step::Field(f)]].concat(), ty, d - 1, names))).collect();
        self.form_of(id, parts)
    }
    /// From here on the names stand for something.
    fn open(&mut self, names: Names) {
        for n in names {
            self.moved.extend(n.moved);
            self.declare_kept(n.v, n.ty, n.mutable, n.loans);
            self.scope.last_mut().unwrap().temp = n.temp;
        }
    }
    /// A condition that may look at everything and change nothing, and does not leave.
    /// What is looked at is still borrowed, as other arms may want it.
    fn guard(&mut self, l: &Look, d: u32) -> Expr {
        let n = self.scope.len();
        let old = (std::mem::replace(&mut self.barrier, n), std::mem::replace(&mut self.inside, n), std::mem::replace(&mut self.still, true), self.refill.take());
        let e = self.briefly(|g| {
            g.locks.extend_from_slice(&l.loans);
            g.expr(Ty::Bool, d)
        });
        (self.barrier, self.inside, self.still, self.refill) = old;
        e
    }
    /// The arms of a `match`.
    pub(super) fn arms(&mut self, l: &Look, t: Ty, d: u32, body: &mut dyn FnMut(&mut Self, usize) -> Expr) -> Vec<Arm> {
        let mut all: Vec<(Case, bool)> = self.cover(l, &[], t, 2).into_iter().map(|c| (c, false)).collect();
        for _ in 0..[0, 0, 1, 1, 2][self.r.below(5)] {
            let mut names = vec![];
            let p = self.test(l, &[], t, 2, &mut names);
            let i = self.r.below(all.len() + 1);
            all.insert(i, ((p, names), self.r.chance(60)));
        }
        let before = self.moved.clone();
        let mut after = vec![];
        let mut out = vec![];
        for (i, ((pat, names), guard)) in all.into_iter().enumerate() {
            self.moved = before.clone();
            out.push(self.nested(|g| {
                let from = g.scope.len();
                g.open(names);
                let guard = once(&pat, guard.then(|| g.guard(l, d.min(2))));
                if guard.is_some() && matches!(g.ret, Ty::R(_)) {
                    // To return a name would borrow for the arms after this as well.
                    g.scope[from..].iter_mut().filter(|n| n.loans.iter().any(|l| l.1)).for_each(|n| n.temp = true);
                }
                Arm { pat, guard, body: body(g, i) }
            }));
            after.append(&mut self.moved);
        }
        self.moved = before;
        self.also(after);
        out
    }

    /// Something to look at with patterns: the expression, its type, and how names see it.
    /// If it is to be kept, `keep`, it may not refer to temporary values.
    pub(super) fn subject(&mut self, d: u32, keep: bool, want: &dyn Fn(&Prog, Ty) -> bool) -> Option<(Expr, Ty, Look)> {
        if !choices() {
            return None;
        }
        let p = self.p;
        let good = |t: Ty| t != Ty::Unit && !t.is_float() && want(p, t);
        let forms = |t: Ty| good(t) && !p.choices(t).is_empty();
        let none = Look { at: None, by: Mode::Val, from: 0, own: true, loans: vec![], temp: !keep, read: false };
        let only = self.r.chance(80);
        let kind = self.r.below(20);
        match kind {
            0..12 => {
                let writes = matches!(kind, 9..12);
                let how = if writes { Use::BorrowMut } else { Use::Read };
                if let Some(s) = self.choose(how, &|t| if writes && t.refers() { false } else if only { forms(t) } else { good(t) && !matches!(t, Ty::V(_) | Ty::A(_) | Ty::Str) }) {
                    let e = self.place(&s, 1);
                    if kind < 6 || s.ty == Ty::Text {
                        return Some((e, s.ty, Look { read: s.lens.contains(&Len::Vector), at: Some(s.at), temp: false, ..none }));
                    }
                    let mut loans = self.scope[s.at.0].loans.clone();
                    let mode = self.scope[s.at.0].mode;
                    loans.push((s.at.clone(), writes));
                    let mut read = false;
                    let e = match e {
                        Expr::Deref(r) if s.at.1.is_empty() && mode.writes() == writes && self.r.chance(80) => {
                            read = true;
                            *r
                        }
                        e => Expr::Ref(writes, b(e)),
                    };
                    return Some((e, s.ty, Look { by: if writes { Mode::Mut } else { Mode::Ref }, loans, temp: false, read, ..none }));
                }
            }
            12..14 => {
                // A look into a list.
                let m = self.r.chance(40);
                let e = any_type(self.r, p, 100).and_then(|t| t.item()).filter(|e| want(p, option(*e)) && !(m && e.refers()))?;
                let (of, loans) = self.kept(|g| g.slice(e, m, d))?;
                let name = [["first", "last", "get"], ["first_mut", "last_mut", "get_mut"]][m as usize][self.r.below(3)];
                let mut args = vec![super::grow::bare(of)];
                if name.starts_with("get") {
                    // What it borrows is still borrowed when the number is worked out.
                    let n = self.locks.len();
                    self.locks.extend_from_slice(&loans);
                    args.push(self.expr(Ty::Usize, d.min(1)));
                    self.locks.truncate(n);
                }
                return Some((meth(name, args), option(e), Look { by: if m { Mode::Mut } else { Mode::Ref }, from: 1, loans, temp: false, ..none }));
            }
            14 => {
                let m = self.r.chance(40);
                if let Some(s) = self.choose(if m { Use::BorrowMut } else { Use::Read }, &|t| matches!(t, Ty::O(_)) && good(t) && !(m && t.refers())) {
                    let e = super::grow::bare(self.place(&s, 1));
                    let mut loans = self.scope[s.at.0].loans.clone();
                    loans.push((s.at.clone(), m));
                    return Some((meth(if m { "as_mut" } else { "as_ref" }, vec![e]), s.ty, Look { by: if m { Mode::Mut } else { Mode::Ref }, from: 1, loans, temp: false, ..none }));
                }
            }
            15 | 16 => {
                let (name, t) = *self.r.pick(&[("", Ty::Text), ("", Ty::Text), ("split_once", option(tuple(vec![Ty::Text; 2]))), ("rsplit_once", option(tuple(vec![Ty::Text; 2]))), ("strip_prefix", option(Ty::Text)), ("strip_suffix", option(Ty::Text))]);
                if !good(t) {
                    return None;
                }
                let (of, loans) = self.kept(|g| g.look(false, d))?;
                let e = if name.is_empty() {
                    of
                } else {
                    let n = self.locks.len();
                    self.locks.extend_from_slice(&loans);
                    let from = self.pattern(d.min(1));
                    self.locks.truncate(n);
                    meth(name, vec![super::grow::bare(of), from])
                };
                return Some((e, t, Look { by: Mode::Str, loans, temp: false, ..none }));
            }
            _ => {}
        }
        for _ in 0..6 {
            let t = if only { any_type(self.r, p, 100).unwrap() } else { self.scalar() };
            if if only { forms(t) } else { good(t) } {
                let e = self.temporary(t, d);
                return Some(if !keep && t != Ty::Text && self.r.chance(25) { (Expr::Ref(false, b(e)), t, Look { by: Mode::Ref, ..none }) } else { (e, t, none) });
            }
        }
        None
    }
    /// `match` or `if let` with a value of this type.
    pub(super) fn chosen(&mut self, ty: Ty, d: u32) -> Option<Expr> {
        let n = self.locks.len();
        let d1 = d.saturating_sub(1);
        if self.r.chance(35) {
            return self.if_let(ty, d1);
        }
        let (e, t, l) = self.subject(d1, false, &|_, _| true)?;
        self.locks.truncate(n);
        // A later arm may return a shared borrow made before the match.
        // Even the first arm must then leave its source alone (seed 695023).
        if matches!(self.ret, Ty::R((_, mode)) if !mode.writes()) && l.loans.iter().all(|l| !l.1) {
            self.locks.extend(l.loans.iter().filter(|l| self.tied.contains(&l.0.0)).cloned());
        }
        let arms = self.arms(&l, t, d1, &mut |g, i| {
            if i > 0 && g.r.chance(5) {
                if let Some(j) = g.jump(d1) {
                    return j;
                }
            }
            if ty == Ty::Unit || g.r.chance(30) { Expr::Block(g.block(ty, d1, if ty == Ty::Unit { 2 } else { 1 })) } else { g.expr(ty, d1) }
        });
        self.locks.truncate(n);
        Some(Expr::Match(b(e), arms))
    }
    /// A condition with at least one `let`, whose names are then in scope, and what may have been
    /// moved away when it fails: any part may be the last one that ran. In seed 517571 a later
    /// part gives a moved variable a new value.
    fn asks(&mut self, d: u32) -> Option<(Expr, Vec<Path>)> {
        let one = |g: &mut Self| {
            let (e, t, l) = g.subject(d, false, &|_, _| true)?;
            let mut names = vec![];
            let p = g.test(&l, &[], t, 2, &mut names);
            g.open(names);
            Some(Expr::Let(p, b(e)))
        };
        let first = self.r.chance(15).then(|| self.expr(Ty::Bool, d));
        let mut gone = if first.is_some() { self.moved.clone() } else { vec![] };
        let note = |all: &mut Vec<Path>, now: &[Path]| now.iter().for_each(|m| if !all.contains(m) { all.push(m.clone()) });
        let mut c = one(self)?;
        note(&mut gone, &self.moved);
        if let Some(x) = first {
            c = bin(Op::AndAnd, x, c);
        }
        for _ in 0..[0, 0, 0, 1, 1, 2][self.r.below(6)] {
            let next = if self.r.chance(45) { one(self) } else { None };
            c = bin(Op::AndAnd, c, next.unwrap_or_else(|| self.expr(Ty::Bool, d.min(1))));
            note(&mut gone, &self.moved);
        }
        Some((c, gone))
    }
    fn if_let(&mut self, ty: Ty, d: u32) -> Option<Expr> {
        let (n, m) = (self.locks.len(), self.scope.len());
        let (c, then, mut mid) = self.nested(|g| {
            let (c, mid) = g.asks(d)?;
            g.locks.truncate(n);
            Some((c, g.block(ty, d, 2), mid))
        })?;
        // How far the condition got is not known here.
        mid.retain(|x| x.0 < m);
        let after = std::mem::replace(&mut self.moved, mid);
        let other = (ty != Ty::Unit || self.r.chance(50)).then(|| b(Expr::Block(self.block(ty, d, 1))));
        self.also(after);
        Some(Expr::If(b(c), then, other))
    }
    /// `let (x, y) = e;` and `let Some(x) = e else { return };`
    pub(super) fn let_pattern(&mut self, d: u32, out: &mut Vec<Stmt>) {
        let n = self.locks.len();
        let must = self.r.chance(50);
        let Some((e, t, l)) = self.subject(d, true, &|p, t| (p.choices(t).len() == 1) != must) else { return };
        self.locks.truncate(n);
        let mut names = vec![];
        if !must {
            let p = self.split(&l, &[], t, 2, &mut names);
            self.open(names);
            out.push(Stmt::Split(p, e, None));
            return;
        }
        let p = self.test(&l, &[], t, 2, &mut names);
        let before = self.moved.clone();
        let other = if self.r.chance(85) { self.jump_block(d) } else { None };
        let other = other.unwrap_or_else(|| Block::stmt(Expr::Panic(vec![Part::Text("no fit".into())])));
        self.moved = before;
        self.open(names);
        out.push(Stmt::Split(p, e, Some(Expr::Block(other))));
    }
    /// `while let`, over something that comes to an end.
    pub(super) fn while_let(&mut self, d: u32) -> Option<Expr> {
        if !choices() {
            return None;
        }
        let (held, n) = (self.held.len(), self.locks.len());
        let of = self.choose(Use::BorrowMut, &|t| matches!(t, Ty::V(_))).filter(|s| s.lens.is_empty() && self.r.chance(70));
        let mut stmts = vec![];
        let own = Look { at: None, by: Mode::Val, from: 0, own: true, loans: vec![], temp: true, read: false };
        let (e, t) = if let Some(s) = of {
            let e = super::grow::bare(self.place(&s, 0));
            self.held.push(self.scope[s.at.0].v);
            (meth("pop", vec![e]), s.ty.item().unwrap())
        } else {
            let t = self.int();
            let v = 173 + self.loops.len() as Var;
            stmts.push(Stmt::Let { v, mutable: true, ty: option(t), typed: true, init: Some(Expr::Variant { ty: option(t), id: SOME, parts: vec![(INNER, num(self.r.below(6) as u128, t))], typed: false }) });
            (Expr::Var(v), t)
        };
        let l = self.nested(|g| {
            g.looped(Ty::Unit, true, |g| {
                let some = |p| Pat::Parts(SOME, vec![(INNER, p)]);
                let mut names = vec![];
                let mut first = vec![];
                let p = if let Expr::Var(v) = e {
                    let x = g.new_name(&names);
                    names.push(Name { v: x, ty: t, mutable: false, loans: vec![], moved: None, temp: false });
                    let less = Expr::Variant { ty: option(t), id: SOME, parts: vec![(INNER, bin(Op::Sub, Expr::Var(x), num(1, t)))], typed: false };
                    let end = Expr::Variant { ty: option(t), id: NONE, parts: vec![], typed: false };
                    let next = Expr::If(b(bin(Op::Gt, Expr::Var(x), num(0, t))), Block::value(less), Some(b(Expr::Block(Block::value(end)))));
                    first.push(Stmt::Expr(Expr::Assign(b(Expr::Var(v)), b(next)), true));
                    Pat::Bind { v: x, mode: Mode::Val, word: false, mutable: false, sub: None }
                } else if g.r.chance(60) {
                    g.bind(&own, &[Step::Field(INNER)], t, &mut names)
                } else {
                    g.test(&own, &[Step::Field(INNER)], t, 1, &mut names)
                };
                g.open(names);
                let mut c = Expr::Let(some(p), b(e));
                if g.r.chance(15) {
                    c = bin(Op::AndAnd, c, g.guard(&own, d.min(1)));
                }
                let mut body = g.block(Ty::Unit, d, 3);
                first.append(&mut body.stmts);
                body.stmts = first;
                Expr::While(b(c), body)
            })
        });
        self.held.truncate(held);
        self.locks.truncate(n);
        if stmts.is_empty() {
            return Some(l);
        }
        stmts.push(Stmt::Expr(l, false));
        Some(Expr::Block(Block { stmts, tail: None }))
    }
    /// `matches!` and what else there is to ask.
    pub(super) fn is_it(&mut self, d: u32) -> Option<Expr> {
        let n = self.locks.len();
        if self.r.chance(30) {
            let (e, t, _) = self.subject(d, false, &|_, t| matches!(t, Ty::O(_) | Ty::Re(_)))?;
            self.locks.truncate(n);
            let names = if let Ty::O(_) = t { ["is_some", "is_none"] } else { ["is_ok", "is_err"] };
            return Some(meth(names[self.r.below(2)], vec![super::grow::bare(e)]));
        }
        let (e, t, l) = self.subject(d, false, &|_, _| true)?;
        self.locks.truncate(n);
        self.nested(|g| {
            let mut names = vec![];
            let p = g.test(&l, &[], t, 2, &mut names);
            g.open(names);
            let guard = g.r.chance(40).then(|| g.guard(&l, d.min(1)));
            let guard = once(&p, guard).map(b);
            Some(Expr::Matches(b(e), p, guard))
        })
    }

    /// Get a value out of an `Option` or `Result`.
    pub(super) fn opened(&mut self, ty: Ty, d: u32) -> Option<Expr> {
        if !choices() {
            return None;
        }
        let d1 = d - 1;
        if matches!(self.ret, Ty::O(_) | Ty::Re(_)) && !self.still && self.refill.is_none() && self.r.chance(60) {
            let from = if let Ty::Re(r) = self.ret { result(ty, r.1) } else { option(ty) };
            return Some(Expr::Try(b(self.expr(from, d1))));
        }
        let of = if self.r.chance(70) { option(ty) } else { result(ty, error(self.r, self.p)) };
        let x = self.expr(of, d1);
        Some(match self.r.below(10) {
            0..6 => meth("unwrap_or", vec![x, self.expr(ty, d1)]),
            6..8 if has_default(ty) => meth("unwrap_or_default", vec![x]),
            _ if matches!(of, Ty::Re(r) if !self.p.debug(r.1)) => meth("unwrap_or", vec![x, self.expr(ty, d1)]),
            _ => {
                // Mostly there is something.
                let some = Expr::Variant { ty: of, id: SOME, parts: vec![(INNER, self.expr(ty, d1.min(1)))], typed: false };
                let x = if matches!(of, Ty::O(_)) && self.r.chance(80) { meth("or", vec![x, some]) } else { x };
                if self.r.chance(50) { meth("unwrap", vec![x]) } else { meth("expect", vec![x, literal(self.r, Ty::Text)]) }
            }
        })
    }
    /// An `Option`, `Result` or tuple as the library makes them.
    pub(super) fn answer(&mut self, ty: Ty, d: u32) -> Option<Expr> {
        let d1 = d - 1;
        self.briefly(|g| match ty {
            Ty::O(t) => {
                let t = *t;
                let kind = g.r.below(9);
                Some(match kind {
                    0 | 1 if t.is_int() => {
                        let name = *g.r.pick(&["checked_add", "checked_sub", "checked_mul", "checked_div", "checked_rem"]);
                        meth(name, vec![g.expr(t, d1), g.expr(t, d1)])
                    }
                    0 | 1 if t == Ty::Char => {
                        let of = super::grow::bare(g.look(false, d1));
                        match g.r.below(3) {
                            0 => meth("chars().next", vec![of]),
                            1 => meth("chars().last", vec![of]),
                            _ => meth("chars().nth", vec![of, num(g.r.below(4) as u128, Ty::Usize)]),
                        }
                    }
                    2 if t == Ty::U32 => meth("to_digit", vec![g.expr(Ty::Char, d1), num([10, 16, 2, 36][g.r.below(4)], Ty::U32)]),
                    2 if t == Ty::Usize => {
                        let of = super::grow::bare(g.look(false, d1));
                        meth(*g.r.pick(&["find", "rfind"]), vec![of, g.pattern(d1)])
                    }
                    2..4 if g.p.clone_(t) => {
                        let of = super::grow::bare(g.slice(t, false, d1));
                        let e = match g.r.below(4) {
                            0 => meth("first", vec![of]),
                            1 => meth("last", vec![of]),
                            _ => meth("get", vec![of, g.expr(Ty::Usize, d1.min(1))]),
                        };
                        meth(if g.p.copy(t) && g.r.chance(70) { "copied" } else { "cloned" }, vec![e])
                    }
                    4 => {
                        let s = g.choose(Use::BorrowMut, &|x| x == vec_of(t))?;
                        meth("pop", vec![super::grow::bare(g.place(&s, 1))])
                    }
                    5 => {
                        let s = g.choose(Use::BorrowMut, &|x| x == ty)?;
                        let of = super::grow::bare(g.place(&s, 1));
                        if g.r.chance(60) {
                            return Some(meth("take", vec![of]));
                        }
                        g.locks.push((s.at.clone(), true));
                        meth("replace", vec![of, g.expr(t, d1)])
                    }
                    6 => meth(*g.r.pick(&["or", "or", "xor"]), vec![g.expr(ty, d1), g.expr(ty, d1)]),
                    7 => {
                        let first = g.scalar();
                        meth("and", vec![g.expr(option(first), d1), g.expr(ty, d1)])
                    }
                    8 => {
                        let e = error(g.r, g.p);
                        if g.r.chance(70) { meth("ok", vec![g.expr(result(t, e), d1)]) } else { meth("err", vec![g.expr(result(e, t), d1)]) }
                    }
                    _ => return None,
                })
            }
            Ty::Re(r) if matches!(r.1, Ty::Fail(_)) && g.r.chance(75) => {
                let name = PARSE.iter().find(|x| x.0 == r.0 && super::infer::parsed(x.1) == ty)?.1;
                let text = if g.r.chance(75) {
                    let n = g.edge(Ty::I32);
                    Expr::Text(match g.r.below(8) {
                        0..4 => n.to_string(),
                        4 => format!("+{n}"),
                        5 => format!("{}.5", n % 1000),
                        6 => format!(" {n}"),
                        _ => ["true", "false", "", "-", "1e3", "inf", "999999999999999999999"][g.r.below(7)].into(),
                    }, 0)
                } else {
                    super::grow::bare(g.look(false, d1))
                };
                Some(meth(name, vec![text]))
            }
            Ty::Re(r) if *r == (Ty::Usize, Ty::Usize) && g.r.chance(50) => {
                let t = g.int();
                let mut n = 0;
                // In order and without equals, so that there is one answer.
                let list = (0..1 + g.r.below(6)).map(|_| {
                    n += 1 + g.r.below(9) as u64;
                    num(n as u128, t)
                });
                let list = Expr::Arr(t, list.collect());
                let x = if g.r.chance(70) { num(g.r.below(20) as u128, t) } else { g.temporary(t, d1.min(1)) };
                Some(meth("binary_search", vec![list, Expr::Ref(false, b(x))]))
            }
            Ty::Re(r) if g.r.chance(50) => Some(meth("ok_or", vec![g.expr(option(r.0), d1), g.expr(r.1, d1)])),
            Ty::T(t) if t.len() == 2 && t[0].is_int() && t[1] == Ty::Bool => {
                let name = *g.r.pick(&["overflowing_add", "overflowing_sub", "overflowing_mul"]);
                Some(meth(name, vec![g.expr(t[0], d1), g.expr(t[0], d1)]))
            }
            _ => None,
        })
    }
    /// The newer methods of numbers.
    pub(super) fn number_method(&mut self, ty: Ty, d: u32) -> Expr {
        if !choices() {
            return self.expr(ty, d);
        }
        if ty == Ty::U32 && self.r.chance(30) {
            let src = self.int();
            let v = if self.r.chance(15) { num(0, src) } else { self.expr(src, d) };
            return meth(*self.r.pick(&["leading_zeros", "trailing_zeros", "count_ones", "count_zeros", "leading_ones", "trailing_ones"]), vec![v]);
        }
        let x = if self.r.chance(10) { num(0, ty) } else { self.expr(ty, d) };
        match self.r.below(15) {
            0..5 => meth(*self.r.pick(&["saturating_add", "saturating_sub", "saturating_mul", "min", "max"]), vec![x, self.expr(ty, d)]),
            5 | 6 if ty.signed() => meth("abs", vec![x]),
            7 => meth("pow", vec![bin(Op::Rem, x, num(6, ty)), num(self.r.below(4) as u128, Ty::U32)]),
            8 => meth("rem_euclid", vec![x, num(1 + self.r.below(20) as u128, ty)]),
            9 => meth(*self.r.pick(&["swap_bytes", "reverse_bits"]), vec![x]),
            10 | 11 => {
                let amt = match self.r.below(4) {
                    0 => num(0, Ty::U32),
                    1 => num(ty.bits() as u128, Ty::U32),
                    2 => num(self.r.below(100) as u128, Ty::U32),
                    _ => self.expr(Ty::U32, d),
                };
                meth(*self.r.pick(&["rotate_left", "rotate_right"]), vec![x, amt])
            }
            12 | 13 => {
                let src = if self.r.chance(50) { ty } else { self.int() };
                let v = if self.r.chance(15) { num(0, src) } else { self.expr(src, d) };
                let e = meth(*self.r.pick(&["leading_zeros", "trailing_zeros", "count_ones", "count_zeros", "leading_ones", "trailing_ones"]), vec![v]);
                if ty == Ty::U32 { e } else { Expr::Cast(Box::new(e), ty) }
            }
            _ => meth(*self.r.pick(&["min", "max"]), vec![x, literal(self.r, ty)]),
        }
    }
}
