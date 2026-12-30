//! Do patterns cover every value? Decided as rustc does: go through the parts of a value from
//! left to right, and for each kind of value that some pattern tells apart, look only at the
//! patterns that still fit.
use super::*;
use super::choice::Mode;

/// A pattern as far as this matters. Numbers are in their order, characters and bools too.
enum Q {
    Any,
    /// Only certain texts or decimals, which never cover everything.
    Never,
    /// All parts of a tuple or struct, or of the variant with this number.
    Parts(u32, Vec<Q>),
    /// So many elements at the beginning and, with a `..` between them, at the end of a list.
    List(Vec<Q>, Option<Vec<Q>>),
    /// From the first to the last.
    Numbers(i128, i128),
    /// The same for 128-bit integers, mapped into `u128` order.
    Wide(u128, u128),
    Or(Vec<Q>),
}
/// Beyond every number of any type: `usize::MAX..` is not empty for rustc.
const BEYOND: i128 = 1 << 100;
/// How many steps are too many. rustc takes long over such patterns too.
const LIMIT: u32 = 200_000;
/// How many parts one after the other may tell values apart: each is a call inside of that for the one before.
const DEEP: u32 = 6_000;
/// How many parts may wait at once, which all are in memory.
const PARTS: usize = 16_000_000;
/// How many cases without a `|` the patterns of a `match` may stand for.
const CASES: usize = 5_000;
/// Name no more cases than this.
const SHOWN: usize = 4;

/// The steps so far, how many are inside of each other, and how many parts these have before them.
#[derive(Default)]
struct Steps { all: u32, deep: u32, parts: usize }

/// Values that are not covered, one text for each part.
type Missing = Vec<Vec<String>>;

impl Checker<'_, '_, '_> {
    /// Look at all patterns once the types are known.
    pub(super) fn cover(&mut self) {
        for i in 0..self.ranges.len() {
            let p = self.p.pats[self.ranges[i] as usize];
            let rt = if p.a != NONE { self.typed().ty(p.a) } else if p.b != NONE { self.typed().ty(p.b) } else { UNIT };
            if rt == U128 {
                let a = (p.a != NONE).then(|| consts::eval128(self.p, self.typed(), p.a).unwrap_or(0));
                let b = (p.b != NONE).then(|| consts::eval128(self.p, self.typed(), p.b).unwrap_or(0));
                let what = match (a, b) {
                    (Some(a), Some(b)) if a > b || a == b && p.flags & CLOSED == 0 => "this range is empty; its first number must be the smaller one",
                    (None, Some(0)) if p.flags & CLOSED == 0 => "this range is empty; there is nothing below its end",
                    _ => continue,
                };
                self.report("bad-pattern", (p.start, p.end), what.into(), None);
                continue;
            }
            let [a, b] = [p.a, p.b].map(|e| if e == NONE { None } else { Some(self.number_of(e)) });
            let what = match (a, b) {
                (Some(None), _) | (_, Some(None)) => "NaN cannot be the end of a range",
                (Some(Some(a)), Some(Some(b))) if a > b || a == b && p.flags & CLOSED == 0 => "this range is empty; its first number must be the smaller one",
                (None, Some(Some(b))) if p.flags & CLOSED == 0 && self.least(p.b) == Some(b) => "this range is empty; there is nothing below its end",
                _ => continue,
            };
            self.report("bad-pattern", (p.start, p.end), what.into(), None);
        }
        for i in 0..self.p.pats.len() {
            let p = self.p.pats[i];
            if p.kind == P::Bind && self.p.extra[p.a as usize + 3] != NONE { self.twice(p) }
        }
        if !self.p.diags.is_empty() { return }
        for i in 0..self.covers.len() {
            let (id, t) = self.covers[i];
            let n = self.node(id);
            let rows: Vec<Q> = match n.kind {
                K::Match => (0..n.c).filter(|i| self.p.extra[(n.b + 3 * i + 1) as usize] == NONE).map(|i| self.simple(self.p.extra[(n.b + 3 * i) as usize])).collect(),
                K::Bind if n.c == NONE => vec![self.simple(self.p.extra[n.a as usize])],
                _ => vec![Q::Any],
            };
            let mut steps = Steps { all: if self.p.pats.iter().any(|p| p.kind == P::Or) && self.cases(n) > CASES { LIMIT + 1 } else { 0 }, deep: 0, parts: 0 };
            if steps.all == 0 && rows.iter().any(|q| matches!(q, Q::Any)) { continue }
            let sure = match n.kind { K::Match => self.has_value(n.a) || t == NEVER || self.is_std_never(t), K::Bind => self.has_value(n.b), _ => true };
            let missing = {
                let rows: Vec<Vec<&Q>> = rows.iter().map(|q| vec![q]).collect();
                let missing = self.missing(&[(t, sure)], &rows, &mut steps, false);
                // Only now it matters whether some of these can have no value.
                if missing.is_empty() { missing } else { self.missing(&[(t, sure)], &rows, &mut steps, true) }
            };
            if steps.all > LIMIT {
                self.report("unsupported", (n.start, n.end), "these patterns are too complicated to tell whether they cover every value; take them apart".into(), None);
            } else if !missing.is_empty() { self.not_covered(n, &missing) }
        }
    }

    /// In `x @ p`, names in `p` must not need what `x` takes or borrows.
    fn twice(&mut self, p: Pat) {
        let how = |c: &Self, p: Pat| {
            let t = c.tt.vars.settle(c.c.decls.get(p.b as usize).map_or(ERR, |d| d.ty));
            let by_ref = p.flags & (BY_REFERENCE | IMPLICIT) != 0;
            if !by_ref { return if c.tt.is_copy(&c.tt.vars, t) { None } else { Some(Mode::Move) } }
            Some(if c.tt.kind(t) == Some(Kind::RefMut) { Mode::RefMut } else { Mode::Ref })
        };
        let Some(outer) = how(self, p) else { return };
        for i in 0..self.p.pats.len() {
            let q = self.p.pats[i];
            if q.kind != P::Bind || q.start <= p.start || q.end > p.end { continue }
            let m = match (outer, how(self, q)) {
                (_, None) | (Mode::Ref, Some(Mode::Ref)) => continue,
                (Mode::Move, _) => "takes the whole value, so nothing is left for",
                _ => "is a reference to the whole value, which cannot be there together with",
            };
            let name = |p: Pat| self.text((self.p.extra[p.a as usize], self.p.extra[p.a as usize + 1]));
            let m = format!("`{}` {m} `{}`", name(p), name(q));
            return self.report("bad-pattern", (q.start, q.end), m, None);
        }
    }

    /// How many patterns without a `|` do the same as those of a `match`, a condition or a `let`?
    fn cases(&self, n: Node) -> usize {
        fn count(q: &Q) -> usize {
            let single = |q: &Q| match q { Q::Numbers(..) | Q::Wide(..) => true, Q::Parts(_, list) => list.is_empty(), _ => false };
            match q {
                Q::Parts(_, list) => list.iter().map(count).fold(1, usize::saturating_mul),
                Q::List(a, b) => a.iter().chain(b.iter().flatten()).map(count).fold(1, usize::saturating_mul),
                Q::Or(list) if !list.iter().all(single) => list.iter().map(count).fold(0, usize::saturating_add),
                _ => 1,
            }
        }
        let list: Vec<u32> = match n.kind { K::Match => (0..n.c).map(|i| self.p.extra[(n.b + 3 * i) as usize]).collect(), K::Bind => vec![self.p.extra[n.a as usize]], _ => vec![n.a] };
        list.into_iter().map(|p| count(&self.simple(p))).fold(0, usize::saturating_add)
    }

    #[cold]
    fn not_covered(&mut self, n: Node, missing: &Missing) {
        let names: Vec<&str> = missing.iter().take(SHOWN - 1).map(|m| m[0].as_str()).collect();
        let list = names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        let list = if missing.len() > names.len() { format!("{list} and more") } else { list };
        if n.kind == K::Bind {
            let p = self.p.pats[self.p.extra[n.a as usize] as usize];
            let m = format!("this pattern does not fit every value: {list} is not covered; use `if let`, `match`, or `let .. else {{ .. }}`");
            return self.report("refutable-pattern", (p.start, p.end), m, None);
        }
        let of = self.span(n.a);
        let m = if self.tt.as_struct(self.res(self.c.tys[n.a as usize])).is_some_and(|s| crate::is_std(s.sym) && self.sigs.name(s.sym) == "ErrorKind") {
            "`ErrorKind` is non-exhaustive, so this match needs a wildcard arm (`_`)".into()
        } else { format!("this `match` does not cover {list}; every value needs an arm") };
        // Behind the last arm, in a line of its own if that one has one.
        let what = if missing.len() > names.len() || names.iter().any(|n| n.contains(['\'', '='])) { "_".to_string() } else { names.join(" | ") };
        let arm = format!("{what} => panic!(\"not handled\")");
        let fix = if n.c == 0 { insert(n.end - 1, &format!(" {arm} "), "add an arm for the rest") } else {
            let last = |k| self.p.extra[(n.b + 3 * (n.c - 1) + k) as usize];
            let first = self.p.pats[last(0) as usize].start;
            let before = self.p.raw(0, first);
            let line = before.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
            let own = before[line..].iter().all(u8::is_ascii_whitespace);
            let gap = if own { format!("\n{}", self.text((line as u32, first))) } else { " ".into() };
            insert(self.node(last(2)).end, &format!(",{gap}{arm}"), "add an arm for the rest")
        };
        self.report("non-exhaustive", of, m, Some(fix));
    }

    /// The value of a constant in a pattern, in the order of its type. For NaN, None.
    pub(super) fn number_of(&self, e: u32) -> Option<i128> {
        let t = self.typed().ty(e);
        if t == I128 { return Some(consts::eval128(self.p, self.typed(), e).unwrap_or(0) as i128) }
        if t == U128 { return None }
        let v = consts::eval(self.p, self.typed(), e).unwrap_or(0);
        if t == F64 {
            let x = f64::from_bits(v);
            // Decimals in their order, with both zeros being one.
            if x.is_nan() { return None }
            let bits = (x.abs().to_bits()) as i128;
            return Some(if x < 0.0 { -bits } else { bits });
        }
        if t == F32 {
            let x = f32::from_bits(v as u32);
            if x.is_nan() { return None }
            let bits = (x.abs().to_bits()) as i128;
            return Some(if x < 0.0 { -bits } else { bits });
        }
        Some(consts::wide(scalar(t), v))
    }
    /// The smallest value of the type of a constant.
    fn least(&self, e: u32) -> Option<i128> {
        let t = self.typed().ty(e);
        if is_float_ty(t) { return None }
        if t == I128 { return Some(i128::MIN) }
        if t == U128 { return Some(0) }
        Some(if is_int_ty(t) && limit(t).1 { -(limit(t).0 as i128) - 1 } else { 0 })
    }

    fn wide_of(&self, e: u32) -> u128 {
        let t = self.typed().ty(e);
        let v = consts::eval128(self.p, self.typed(), e).unwrap_or(0);
        if t == I128 { v ^ (1u128 << 127) } else { v }
    }

    fn simple(&self, id: u32) -> Q {
        let p = self.p.pats[id as usize];
        let t = self.c.pats[id as usize].ty;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => Q::Any,
            P::Bind => match self.p.extra[p.a as usize + 3] { NONE => Q::Any, sub => self.simple(sub) },
            P::Value if self.typed().ty(p.a) >= STRUCT || is_float_ty(self.typed().ty(p.a)) => Q::Never,
            P::Value if is_128_ty(self.typed().ty(p.a)) => { let v = self.wide_of(p.a); Q::Wide(v, v) }
            P::Value => self.number_of(p.a).map_or(Q::Never, |v| Q::Numbers(v, v)),
            P::Range if is_float_ty(self.tt.vars.settle(t)) => Q::Never,
            P::Range if is_128_ty(self.tt.vars.settle(t)) => {
                let lo = if p.a == NONE { 0 } else { self.wide_of(p.a) };
                let hi = if p.b == NONE { u128::MAX } else {
                    let b = self.wide_of(p.b);
                    if p.flags & CLOSED != 0 { b } else { b.saturating_sub(1) }
                };
                Q::Wide(lo, hi)
            }
            P::Range => {
                let end = |e: u32, open| if e == NONE { open } else { self.number_of(e).unwrap_or(0) };
                Q::Numbers(end(p.a, -BEYOND), end(p.b, BEYOND) - (p.b != NONE && p.flags & CLOSED == 0) as i128)
            }
            P::Ref => self.simple(p.a),
            P::Or => Q::Or((0..p.b).map(|i| self.simple(self.p.extra[(p.a + i) as usize])).collect()),
            P::Tuple | P::Variant => {
                let count = self.count_parts(t, if p.kind == P::Tuple { NONE } else { p.c });
                let list = &self.p.extra[p.a as usize..(p.a + p.b) as usize];
                let mut parts = vec![];
                for (i, &q) in list.iter().enumerate() {
                    if self.p.pats[q as usize].kind != P::Rest { parts.push(self.simple(q)); continue }
                    for _ in 0..(count + 1).saturating_sub(list.len()) { parts.push(Q::Any) }
                    debug_assert!(i < list.len());
                }
                Q::Parts(if p.kind == P::Tuple { 0 } else { p.c }, parts)
            }
            P::List => {
                let list = &self.p.extra[p.a as usize..(p.a + p.b) as usize];
                let all = |list: &[u32]| list.iter().map(|q| self.simple(*q)).collect::<Vec<_>>();
                match list.iter().position(|q| self.p.is_rest(*q)) {
                    Some(i) => Q::List(all(&list[..i]), Some(all(&list[i + 1..]))),
                    None => Q::List(all(list), None),
                }
            }
            P::Struct => {
                let count = self.count_parts(t, p.c);
                let first = if p.c == NONE { 0 } else { self.way_of(t, p.c).0 };
                let mut parts: Vec<Q> = (0..count).map(|_| Q::Any).collect();
                for i in 0..p.b as usize {
                    let at = p.a as usize + i * 4;
                    parts[(self.p.extra[at + 2] - first) as usize] = self.simple(self.p.extra[at + 3]);
                }
                Q::Parts(if p.c == NONE { 0 } else { p.c }, parts)
            }
        }
    }
    fn count_parts(&self, t: Tv, way: u32) -> usize {
        if way != NONE { return self.way_of(t, way).1 as usize }
        let t = self.res(t);
        self.tt.as_struct(t).map_or_else(|| self.tt.parts(t, Kind::Tuple).len(), |s| s.count as usize)
    }
    /// The first part of a variant and how many there are.
    fn way_of(&self, t: Tv, way: u32) -> (u32, u32) {
        let t = self.res(t);
        if let Some(s) = self.tt.as_struct(t) { let v = &self.tt.variants_of(s)[way as usize]; return (v.first, v.count) }
        if self.tt.kind(t) == Some(Kind::Option) { (0, way) } else { (way, 1) }
    }
    /// How many variants a type has, or None if it is no enum.
    fn count_ways(&self, t: Tv) -> Option<u32> {
        match self.tt.kind(t) {
            Some(Kind::Option | Kind::Result) => Some(2),
            Some(_) => None,
            None => self.tt.as_struct(t).and_then(|s| s.variants).map(|(from, to)| to - from),
        }
    }
    /// How a pattern for that variant, or for a tuple or struct, is written around these.
    fn way_text(&self, t: Tv, way: u32, parts: &[String]) -> String {
        let list = parts.join(", ");
        let Some(s) = self.tt.as_struct(t) else {
            return match self.tt.kind(t) {
                Some(Kind::Option) if way == 0 => "None".into(), Some(Kind::Option) => format!("Some({list})"),
                Some(Kind::Result) => format!("{}({list})", if way == 0 { "Ok" } else { "Err" }),
                _ if parts.len() == 1 => format!("({list},)"),
                _ => format!("({list})"),
            };
        };
        let mut name = self.sigs.name(s.sym).to_string();
        let mut first = 0;
        if s.variants.is_some() {
            let v = &self.tt.variants_of(s)[way as usize];
            if crate::is_std(s.sym) && name == "ErrorKind" { return "_".into() }
            name = format!("{name}::{}", v.name);
            first = v.first;
            match v.form { crate::Form::Plain => return name, crate::Form::Tuple => return format!("{name}({list})"), _ => {} }
        }
        let fields = &self.tt.fields_of(s)[first as usize..];
        let list: Vec<String> = parts.iter().zip(fields).filter(|p| *p.0 != "_").map(|(p, f)| format!("{}: {p}", f.name)).collect();
        if list.len() == parts.len() { format!("{name} {{ {} }}", list.join(", ")) } else if list.is_empty() { format!("{name} {{ .. }}") } else { format!("{name} {{ {}, .. }}", list.join(", ")) }
    }

    /// Whether a place or value surely holds a value of its type: not if a reference leads there.
    fn has_value(&self, e: u32) -> bool {
        let n = self.node(e);
        match n.kind {
            K::Deref => false,
            K::Field => n.b != crate::instance::BOXED && !self.tt.is_ref(self.typed().ty(n.a)) && self.has_value(n.a),
            K::Index => self.tt.kind(self.typed().ty(n.a)) == Some(Kind::Array) && self.has_value(n.a),
            _ => true,
        }
    }
    /// Whether no value of the type can be made, as `Infallible` is in it. An `enum` without variants is refused.
    fn has_none(&self, t: Tv) -> bool { self.none_in(t, &mut vec![], 0) }
    /// `known`: the types looked at so far.
    fn none_in(&self, t: Tv, known: &mut Vec<(Tv, bool)>, depth: u32) -> bool {
        let t = self.tt.vars.settle(t);
        if t < STRUCT || depth > 200 { return t == NEVER }
        if let Some(k) = known.iter().find(|k| k.0 == t) { return k.1 }
        // rustc does not look into types of the library, nor at fields that cannot be seen from here.
        if self.tt.as_struct(t).is_some_and(|s| crate::is_std(s.sym)) { return self.is_std_never(t) }
        let none = if let Some(d) = self.tt.get(t).filter(|d| d.kind == Kind::Array) { d.len > 0 && !crate::types::is_open(d.len) && self.none_in(d.elem, known, depth + 1) } else {
            let hidden = |i: u32| self.tt.as_struct(t).is_some_and(|s| self.tt.fields_of(s).get(i as usize).is_some_and(|f| !self.tt.sees_field(f)));
            match self.count_ways(t) {
                Some(n) => (0..n).all(|w| { let (first, count) = self.way_of(t, w); (first..first + count).any(|i| self.none_in(self.part_type(t, i), known, depth + 1)) }),
                None if self.tt.is_compound(t) || self.tt.as_struct(t).is_some() => (0..self.count_parts(t, NONE) as u32).any(|i| !hidden(i) && self.none_in(self.part_type(t, i), known, depth + 1)),
                None => false,
            }
        };
        known.push((t, none));
        none
    }
    fn is_std_never(&self, t: Tv) -> bool { self.tt.as_struct(self.tt.vars.settle(t)).is_some_and(|s| crate::is_std(s.sym) && self.sigs.name(s.sym) == "Infallible") }
    /// Whether every value of the type is of that variant, which has no parts: the others can have no value.
    pub(super) fn is_only_way(&self, t: Tv, way: u32) -> bool {
        self.count_ways(t) == Some(1) || self.missing(&[(t, true)], &[vec![&Q::Parts(way, vec![])]], &mut Steps::default(), true).is_empty()
    }

    /// Values of these types that none of the rows covers, at most about `SHOWN`. With `false`, rustc wants a
    /// pattern even for those that cannot be made, as a reference leads there. `empty`: the others may be left out.
    fn missing(&self, types: &[(Tv, bool)], rows: &[Vec<&Q>], steps: &mut Steps, empty: bool) -> Missing {
        // Parts that every row fits, whatever they are, tell nothing.
        let same = if types.len() < 16 || rows.is_empty() { 0 } else { (0..types.len()).take_while(|i| rows.iter().all(|r| matches!(r[*i], Q::Any))).count() };
        if same > 1 {
            if empty && types.iter().any(|t| t.1 && self.has_none(t.0)) { return vec![] }
            let rows: Vec<Vec<&Q>> = rows.iter().map(|r| r[same..].to_vec()).collect();
            let found = self.missing(&types[same..], &rows, steps, empty);
            return found.into_iter().map(|m| std::iter::repeat_n("_".to_string(), same).chain(m).collect()).collect();
        }
        steps.all += 1 + rows.len() as u32 / 8;
        steps.deep += 1;
        let parts = types.len() * (1 + rows.len());
        steps.parts += parts;
        if steps.deep > DEEP || steps.parts > PARTS { steps.all = LIMIT + 1 }
        let found = self.missing_from(types, rows, steps, empty);
        steps.deep -= 1;
        steps.parts -= parts;
        found
    }
    fn missing_from<'q>(&self, types: &[(Tv, bool)], rows: &[Vec<&'q Q>], steps: &mut Steps, empty: bool) -> Missing {
        if steps.all > LIMIT || empty && types.iter().any(|t| t.1 && self.has_none(t.0)) { return vec![] }
        let Some(&(t, mut sure)) = types.first() else { return if rows.is_empty() { vec![vec![]] } else { vec![] } };
        if rows.is_empty() { return vec![types.iter().map(|_| "_".to_string()).collect()] }
        let mut t = self.tt.vars.settle(t);
        while self.tt.is_ref(t) { (t, sure) = (self.tt.vars.settle(self.behind(t)), false) }
        if rows.iter().any(|r| matches!(r[0], Q::Or(_))) {
            let mut all = vec![];
            for r in rows { spread(r, &mut all) }
            return self.missing(types, &all, steps, empty);
        }
        let rest = &types[1..];
        // The rows that fit whatever stands here.
        let others = || rows.iter().filter(|r| matches!(r[0], Q::Any)).map(|r| r[1..].to_vec()).collect::<Vec<_>>();
        let with = |text: String, found: Missing| found.into_iter().map(move |m| std::iter::once(text.clone()).chain(m).collect());
        let mut out: Missing = vec![];
        if rows.iter().any(|r| matches!(r[0], Q::List(..))) {
            // Lists of each length that some pattern is for, and all that are longer.
            let (mut front, mut back, mut exact) = (0, 0, 0);
            for r in rows {
                match r[0] { Q::List(a, None) => exact = exact.max(a.len() + 1), Q::List(a, Some(b)) => (front, back) = (front.max(a.len()), back.max(b.len())), _ => {} }
            }
            let most = exact.max(front + back);
            let (elem, len) = self.tt.get(t).map_or((ERR, 0), |d| (d.elem, if d.kind == Kind::Array { Some(d.len as usize) } else { None }.map_or(usize::MAX, |n| n)));
            let lengths = if len == usize::MAX { 0..=most } else { len.min(most)..=len.min(most) };
            for n in lengths {
                if out.len() >= SHOWN { break }
                // The rows with their patterns for the first and the last of the elements.
                let more = n == most && len != n;
                let tail = if more { back } else { 0 };
                let fitting: Vec<Vec<&Q>> = rows.iter().filter_map(|r| {
                    let mut new = vec![&Q::Any; n];
                    match r[0] {
                        Q::Any => {}
                        Q::List(a, None) if a.len() == n && !more => new = a.iter().collect(),
                        Q::List(a, Some(b)) if a.len() + b.len() <= n => {
                            for (to, q) in new.iter_mut().zip(a) { *to = q }
                            for (to, q) in new[n - b.len()..].iter_mut().zip(b) { *to = q }
                        }
                        _ => return None,
                    }
                    new.extend(&r[1..]);
                    Some(new)
                }).collect();
                let mut inner = vec![(elem, sure); n];
                inner.extend(rest);
                for m in self.missing(&inner, &fitting, steps, empty) {
                    let (parts, after) = m.split_at(n);
                    let (a, b) = parts.split_at(n - tail);
                    let mut all = a.to_vec();
                    if more { all.push("..".into()) }
                    all.extend_from_slice(b);
                    let mut m = vec![format!("[{}]", all.join(", "))];
                    m.extend_from_slice(after);
                    out.push(m);
                }
            }
            return out;
        }
        let ways = self.count_ways(t);
        if ways.is_some() || rows.iter().any(|r| matches!(r[0], Q::Parts(..))) {
            // Ordering is non-exhaustive outside the standard library.
            if let Some(s) = self.tt.as_struct(t) && crate::is_std(s.sym) && matches!(self.sigs.name(s.sym), "AtomicOrdering" | "IntErrorKind") {
                return with("_".into(), self.missing(rest, &others(), steps, empty)).collect();
            }
            let mut used = vec![false; ways.unwrap_or(1) as usize];
            for r in rows { if let Q::Parts(w, _) = r[0] { used[*w as usize] = true } }
            // The rows that fit each variant, if there are many.
            let mut each: Vec<Vec<&Vec<&Q>>> = vec![vec![]; if rows.len() < 64 { 0 } else { used.len() }];
            if !each.is_empty() { for r in rows {
                match r[0] { Q::Any => for (e, _) in each.iter_mut().zip(&used).filter(|u| *u.1) { e.push(r) }, Q::Parts(w, _) => each[*w as usize].push(r), _ => {} }
            } }
            let mut unused = None;
            let any = !used.contains(&true);
            for w in 0..used.len() as u32 {
                if out.len() >= SHOWN { break }
                let (first, count) = if ways.is_some() { self.way_of(t, w) } else { (0, self.count_parts(t, NONE) as u32) };
                if !used[w as usize] {
                    if empty && sure && (first..first + count).any(|i| self.has_none(self.part_type(t, i))) { continue }
                    let found = unused.get_or_insert_with(|| self.missing(rest, &others(), steps, empty));
                    if any { out.extend(with("_".into(), found.clone())); break }
                    let blank = vec!["_".to_string(); count as usize];
                    out.extend(with(self.way_text(t, w, &blank), found.clone()));
                    continue;
                }
                let mut inner: Vec<(Tv, bool)> = (first..first + count).map(|i| (self.part_type(t, i), sure)).collect();
                inner.extend(rest);
                let one = |r: &Vec<&'q Q>| {
                    let mut new: Vec<&Q> = match r[0] {
                        Q::Any => vec![&Q::Any; count as usize],
                        Q::Parts(v, parts) if *v == w => parts.iter().collect(),
                        _ => return None,
                    };
                    new.extend(&r[1..]);
                    Some(new)
                };
                let fitting: Vec<Vec<&Q>> = match each.get(w as usize) { Some(few) => few.iter().filter_map(|r| one(r)).collect(), None => rows.iter().filter_map(one).collect() };
                for m in self.missing(&inner, &fitting, steps, empty) {
                    let (parts, after) = m.split_at(count as usize);
                    let mut m = vec![self.way_text(t, w, parts)];
                    m.extend_from_slice(after);
                    out.push(m);
                }
            }
            return out;
        }
        if rows.iter().any(|r| matches!(r[0], Q::Wide(..))) {
            let mut cuts = vec![0u128];
            for r in rows {
                if let Q::Wide(a, b) = r[0] {
                    cuts.push(*a);
                    if let Some(next) = b.checked_add(1) { cuts.push(next) }
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            for i in 0..cuts.len() {
                if out.len() >= SHOWN { return out }
                let a = cuts[i];
                let b = cuts.get(i + 1).map_or(u128::MAX, |&n| n - 1);
                let fits = |q: &Q| match q { Q::Any => true, Q::Wide(x, y) => *x <= a && b <= *y, _ => false };
                let fitting: Vec<Vec<&Q>> = rows.iter().filter(|r| fits(r[0])).map(|r| r[1..].to_vec()).collect();
                let found = self.missing(rest, &fitting, steps, empty);
                if !found.is_empty() { out.extend(with(wide_text(t, a, b), found)) }
            }
            return out;
        }
        let numbers = rows.iter().any(|r| matches!(r[0], Q::Numbers(..)));
        if !numbers { return with("_".into(), self.missing(rest, &others(), steps, empty)).collect() }
        // Between two of these ends, all numbers are treated alike.
        let mut cuts = vec![];
        for r in rows { if let Q::Numbers(a, b) = r[0] { cuts.extend([*a, *b + 1]) } }
        for (from, to) in domain(t) {
            let mut ends: Vec<i128> = cuts.iter().copied().filter(|c| *c > from && *c <= to).collect();
            ends.extend([from, to + 1]);
            ends.sort_unstable();
            ends.dedup();
            for pair in ends.windows(2) {
                if out.len() >= SHOWN { return out }
                let (a, b) = (pair[0], pair[1] - 1);
                let fits = |q: &Q| match q { Q::Any => true, Q::Numbers(x, y) => *x <= a && b <= *y, _ => false };
                let fitting: Vec<Vec<&Q>> = rows.iter().filter(|r| fits(r[0])).map(|r| r[1..].to_vec()).collect();
                let found = self.missing(rest, &fitting, steps, empty);
                if !found.is_empty() { out.extend(with(numbers_text(t, a, b), found)) }
            }
        }
        out
    }
}

/// The rows that a row whose first pattern is a choice stands for.
fn spread<'q>(r: &[&'q Q], all: &mut Vec<Vec<&'q Q>>) {
    let Q::Or(list) = r[0] else { all.push(r.to_vec()); return };
    for q in list {
        let mut new = r.to_vec();
        new[0] = q;
        spread(&new, all);
    }
}

/// The values of a type. Two of them may be as many as fit in 64 bits, but rustc does not say so.
fn domain(t: Tv) -> Vec<(i128, i128)> {
    match t {
        BOOL => vec![(0, 1)],
        CHAR => vec![(0, 0xD7FF), (0xE000, 0x10FFFF)],
        USIZE => vec![(0, BEYOND)],
        ISIZE => vec![(-BEYOND, BEYOND)],
        t if is_int_ty(t) => { let (max, signed) = limit(t); vec![(if signed { -(max as i128) - 1 } else { 0 }, max as i128)] }
        _ => vec![(-BEYOND, BEYOND)],
    }
}
fn wide_text(t: Tv, a: u128, b: u128) -> String {
    let signed = t == I128;
    let name = crate::item::prim_name(t);
    let one = |v: u128| {
        if v == u128::MAX { return format!("{name}::MAX") }
        if signed {
            let s = (v ^ (1u128 << 127)) as i128;
            if s == i128::MIN { format!("{name}::MIN") } else { s.to_string() }
        } else { v.to_string() }
    };
    if a == b { return one(a) }
    match (a == 0, b == u128::MAX) {
        (true, true) => "_".into(),
        (true, false) => format!("..={}", one(b)),
        (false, true) => format!("{}..", one(a)),
        (false, false) => format!("{}..={}", one(a), one(b)),
    }
}
fn numbers_text(t: Tv, a: i128, b: i128) -> String {
    if t == BOOL { return if a == b { (a == 1).to_string() } else { "_".into() } }
    if t == CHAR {
        let one = |v: i128| char::from_u32(v as u32).unwrap_or('?');
        return if a == b { format!("{:?}", one(a)) } else { format!("{:?}..={:?}", one(a), one(b)) };
    }
    let name = crate::item::prim_name(t);
    let (max, signed) = if is_int_ty(t) { limit(t) } else { (0, true) };
    let (max, min) = (max as i128, if signed { -(max as i128) - 1 } else { 0 });
    let one = |v: i128| if v == max { format!("{name}::MAX") } else if v == min && signed { format!("{name}::MIN") } else { v.to_string() };
    if a > max || a < min && b < min { return "_".into() }
    if a == b { return one(a) }
    match (a <= min, b >= max) { (true, true) => "_".into(), (true, _) => format!("..={}", one(b)), (_, true) => format!("{}..", one(a)), _ => format!("{}..={}", one(a), one(b)) }
}
