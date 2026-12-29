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
    /// From the first to the last.
    Numbers(i128, i128),
    Or(Vec<Q>),
}
/// Beyond every number of any type: `usize::MAX..` is not empty for rustc.
const BEYOND: i128 = 1 << 100;
/// How many steps are too many. rustc takes long over such patterns too.
const LIMIT: u32 = 200_000;
/// How many cases without a `|` the patterns of a `match` may stand for.
const CASES: usize = 5_000;
/// Name no more cases than this.
const SHOWN: usize = 4;

/// Values that are not covered, one text for each part.
type Missing = Vec<Vec<String>>;

impl Checker<'_, '_, '_> {
    /// Look at all patterns once the types are known.
    pub(super) fn cover(&mut self) {
        for i in 0..self.ranges.len() {
            let p = self.p.pats[self.ranges[i] as usize];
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
            let mut steps = if self.p.pats.iter().any(|p| p.kind == P::Or) && self.cases(n) > CASES { LIMIT + 1 } else { 0 };
            if steps == 0 && rows.iter().any(|q| matches!(q, Q::Any)) { continue }
            let missing = self.missing(&[t], &rows.iter().map(|q| vec![q]).collect::<Vec<_>>(), &mut steps);
            if steps > LIMIT {
                self.report("unsupported", (n.start, n.end), "these patterns are too complicated to tell whether they cover every value; take them apart".into(), None);
            } else if !missing.is_empty() { self.not_covered(n, &missing) }
        }
    }

    /// In `x @ p`, names in `p` must not need what `x` takes or borrows.
    fn twice(&mut self, p: Pat) {
        let how = |c: &Self, p: Pat| {
            let t = c.c.vars.settle(c.c.decls.get(p.b as usize).map_or(ERR, |d| d.ty));
            let by_ref = p.flags & (BY_REFERENCE | IMPLICIT) != 0;
            if !by_ref { return if c.tt.is_copy(&c.c.vars, t) { None } else { Some(Mode::Move) } }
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
            let single = |q: &Q| match q { Q::Numbers(..) => true, Q::Parts(_, list) => list.is_empty(), _ => false };
            match q {
                Q::Parts(_, list) => list.iter().map(count).fold(1, usize::saturating_mul),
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
        let m = format!("this `match` does not cover {list}; every value needs an arm");
        // Behind the last arm, in a line of its own if that one has one.
        let what = if missing.len() > names.len() || names.iter().any(|n| n.contains(['\'', '='])) { "_".to_string() } else { names.join(" | ") };
        let arm = format!("{what} => panic!(\"not handled\")");
        let fix = if n.c == 0 { insert(n.end - 1, &format!(" {arm} "), "add an arm for the rest") } else {
            let last = |k| self.p.extra[(n.b + 3 * (n.c - 1) + k) as usize];
            let first = self.p.pats[last(0) as usize].start;
            let before = self.p.src(0, first);
            let line = before.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
            let own = before[line..].iter().all(u8::is_ascii_whitespace);
            let gap = if own { format!("\n{}", self.text((line as u32, first))) } else { " ".into() };
            insert(self.node(last(2)).end, &format!(",{gap}{arm}"), "add an arm for the rest")
        };
        self.report("non-exhaustive", of, m, Some(fix));
    }

    /// The value of a constant in a pattern, in the order of its type. For NaN, None.
    pub(super) fn number_of(&self, e: u32) -> Option<i128> {
        let v = consts::eval(self.p, &self.c, e).unwrap_or(0);
        let t = self.c.ty(e);
        if t != F64 { return Some(consts::wide(scalar(t), v)) }
        let x = f64::from_bits(v);
        // Decimals in their order, with both zeros being one.
        if x.is_nan() { return None }
        let bits = (x.abs().to_bits()) as i128;
        Some(if x < 0.0 { -bits } else { bits })
    }
    /// The smallest value of the type of a constant.
    fn least(&self, e: u32) -> Option<i128> {
        let t = self.c.ty(e);
        if t == F64 { return None }
        Some(if is_int_ty(t) && limit(t).1 { -(limit(t).0 as i128) - 1 } else { 0 })
    }

    fn simple(&self, id: u32) -> Q {
        let p = self.p.pats[id as usize];
        let t = self.c.pats[id as usize].ty;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => Q::Any,
            P::Bind => match self.p.extra[p.a as usize + 3] { NONE => Q::Any, sub => self.simple(sub) },
            P::Value if self.c.ty(p.a) >= STRUCT || self.c.ty(p.a) == F64 => Q::Never,
            P::Value => self.number_of(p.a).map_or(Q::Never, |v| Q::Numbers(v, v)),
            P::Range if self.c.vars.settle(t) == F64 => Q::Never,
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
            name = format!("{name}::{}", v.name);
            first = v.first;
            match v.form { crate::Form::Plain => return name, crate::Form::Tuple => return format!("{name}({list})"), _ => {} }
        }
        let fields = &self.tt.fields_of(s)[first as usize..];
        let list: Vec<String> = parts.iter().zip(fields).filter(|p| *p.0 != "_").map(|(p, f)| format!("{}: {p}", f.name)).collect();
        if list.len() == parts.len() { format!("{name} {{ {} }}", list.join(", ")) } else if list.is_empty() { format!("{name} {{ .. }}") } else { format!("{name} {{ {}, .. }}", list.join(", ")) }
    }

    /// Values of these types that none of the rows covers, at most about `SHOWN`.
    fn missing(&self, types: &[Tv], rows: &[Vec<&Q>], steps: &mut u32) -> Missing {
        *steps += 1 + rows.len() as u32 / 8;
        if *steps > LIMIT { return vec![] }
        let Some(&t) = types.first() else { return if rows.is_empty() { vec![vec![]] } else { vec![] } };
        if rows.is_empty() { return vec![types.iter().map(|_| "_".to_string()).collect()] }
        let mut t = self.c.vars.settle(t);
        while self.tt.is_ref(t) { t = self.c.vars.settle(self.behind(t)) }
        if rows.iter().any(|r| matches!(r[0], Q::Or(_))) {
            let mut all = vec![];
            for r in rows { spread(r, &mut all) }
            return self.missing(types, &all, steps);
        }
        let rest = &types[1..];
        // The rows that fit whatever stands here.
        let others = || rows.iter().filter(|r| matches!(r[0], Q::Any)).map(|r| r[1..].to_vec()).collect::<Vec<_>>();
        let with = |text: String, found: Missing| found.into_iter().map(move |m| std::iter::once(text.clone()).chain(m).collect());
        let mut out: Missing = vec![];
        let ways = self.count_ways(t);
        if ways.is_some() || rows.iter().any(|r| matches!(r[0], Q::Parts(..))) {
            let mut used = vec![false; ways.unwrap_or(1) as usize];
            for r in rows { if let Q::Parts(w, _) = r[0] { used[*w as usize] = true } }
            let mut unused = None;
            let any = !used.contains(&true);
            for w in 0..used.len() as u32 {
                if out.len() >= SHOWN { break }
                let (first, count) = if ways.is_some() { self.way_of(t, w) } else { (0, self.count_parts(t, NONE) as u32) };
                if !used[w as usize] {
                    let found = unused.get_or_insert_with(|| self.missing(rest, &others(), steps));
                    if any { out.extend(with("_".into(), found.clone())); break }
                    let blank = vec!["_".to_string(); count as usize];
                    out.extend(with(self.way_text(t, w, &blank), found.clone()));
                    continue;
                }
                let mut inner: Vec<Tv> = (first..first + count).map(|i| self.part_type(t, i)).collect();
                inner.extend(rest);
                let fitting: Vec<Vec<&Q>> = rows.iter().filter_map(|r| {
                    let mut new: Vec<&Q> = match r[0] {
                        Q::Any => vec![&Q::Any; count as usize],
                        Q::Parts(v, parts) if *v == w => parts.iter().collect(),
                        _ => return None,
                    };
                    new.extend(&r[1..]);
                    Some(new)
                }).collect();
                for m in self.missing(&inner, &fitting, steps) {
                    let (parts, after) = m.split_at(count as usize);
                    let mut m = vec![self.way_text(t, w, parts)];
                    m.extend_from_slice(after);
                    out.push(m);
                }
            }
            return out;
        }
        let numbers = rows.iter().any(|r| matches!(r[0], Q::Numbers(..)));
        if !numbers { return with("_".into(), self.missing(rest, &others(), steps)).collect() }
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
                let found = self.missing(rest, &fitting, steps);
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
