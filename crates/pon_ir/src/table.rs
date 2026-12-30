//! A tree of comparisons of one number as a table: which numbers lead where. Shared by all that make one of a `match`.
use crate::CmpOp;

/// The tests of a tree in the order they are found, each with the one that leads to it and how many are before it.
/// A long row of `if` is not followed to its end, so what one tree costs has a limit.
#[derive(Default)]
pub struct Tree { from: Vec<(u32, u32)> }
impl Tree {
    const MAX_DEPTH: u32 = 64;
    pub fn root(&mut self) { self.from.clear(); self.from.push((0, 0)); }
    /// Is there room for tests behind the test `i`?
    pub fn goes_on(&self, i: usize) -> bool { self.from[i].1 < Self::MAX_DEPTH && self.from.len() < MAX_TESTS }
    pub fn add(&mut self, i: usize) { self.from.push((i as u32, self.from[i].1 + 1)); }
    /// No table came of it, but a part of the tree may have one. This gives the tests that need no look of their own: more
    /// than half of the tree starts at each, so what was wrong is there too. Else a row of tests is looked at from each of them.
    /// `sparse`: no part of the tests found has a table.
    pub fn as_bad(&self, sparse: bool) -> impl Iterator<Item = usize> {
        let mut size = vec![1u32; self.from.len()];
        for i in (1..size.len()).rev() { size[self.from[i].0 as usize] += size[i]; }
        let all = sparse && size.len() < MAX_TESTS && self.from.iter().all(|f| f.1 < Self::MAX_DEPTH);
        let most = if all { 0 } else { size.len() as u32 / 2 };
        size.into_iter().enumerate().skip(1).filter(move |s| s.1 > most).map(|s| s.0)
    }
}

const MAX_TESTS: usize = 1 << 14;
const MAX_WIDTH: u64 = 1 << 14;
/// Is a table for so many numbers small enough, if so many parts lead somewhere?
pub fn is_dense(width: u64, parts: usize) -> bool { width <= MAX_WIDTH && width <= 10 * parts as u64 }

/// Are there nowhere `few` borders as near to each other as they are somewhere in every table? `borders` as `plan` leaves them.
pub fn is_sparse(few: usize, bits: u32, borders: &[u64]) -> bool {
    let n = borders.len();
    n < few || (0..n).all(|i| borders[(i + few - 1) % n].wrapping_sub(borders[i]) & u64::MAX >> (64 - bits) > 20 * few as u64)
}

/// Whether the lowest `bits` of a number, with `add` added to it, are `op` to `c`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Test { pub bits: u32, pub add: u64, pub op: CmpOp, pub signed: bool, pub c: u64 }

impl Test {
    pub fn cut(&self, n: u64) -> u64 { n & u64::MAX >> (64 - self.bits) }
    pub fn holds(&self, n: u64) -> bool {
        let sign = if self.signed { 1 << (self.bits - 1) } else { 0 };
        let (n, c) = (self.cut(n.wrapping_add(self.add)) ^ sign, self.cut(self.c) ^ sign);
        match self.op { CmpOp::Eq => n == c, CmpOp::Ne => n != c, CmpOp::Lt => n < c, CmpOp::Le => n <= c, CmpOp::Gt => n > c, CmpOp::Ge => n >= c }
    }
    /// The answer can only change at these numbers.
    pub fn borders(&self, all: &mut Vec<u64>) {
        let least = if self.signed { 1 << (self.bits - 1) } else { 0 };
        let (from, to) = match self.op {
            CmpOp::Eq | CmpOp::Ne => (self.c, self.c.wrapping_add(1)),
            CmpOp::Lt | CmpOp::Ge => (least, self.c),
            CmpOp::Le | CmpOp::Gt => (least, self.c.wrapping_add(1)),
        };
        for n in [from, to] { all.push(self.cut(n.wrapping_sub(self.add))) }
    }
}

/// Where `from`, `from + 1` and so on lead to. All other numbers go to `other`.
#[derive(Debug)]
pub struct Plan<E> { pub from: u64, pub to: Vec<E>, pub other: E }

/// `go`: where a number leads to. None if comparing is as good, which it is for fewer than `few` parts.
pub fn plan<E: Copy>(few: usize, bits: u32, borders: &mut Vec<u64>, go: impl Fn(u64) -> E, same: impl Fn(E, E) -> bool) -> Option<Plan<E>> {
    borders.sort_unstable();
    borders.dedup();
    let cut = |n: u64| n & u64::MAX >> (64 - bits);
    // The numbers are a circle. If they are too far apart, there is no need to see where they lead. The ends of the type
    // alone do not say that something changes there.
    let ends = [0, 1 << (bits - 1)];
    let (mut first, mut last, mut gap, mut count) = (None, 0, 0, 0);
    for &n in borders.iter().filter(|n| !ends.contains(n)) {
        if first.is_none() { first = Some(n) } else { gap = gap.max(n - last) }
        (last, count) = (n, count + 1);
    }
    gap = gap.max(cut(first?.wrapping_sub(last)));
    if !is_dense(cut(gap.wrapping_neg()), count + ends.len()) { return None }
    let mut parts: Vec<(u64, E)> = vec![];
    for &n in &*borders {
        let e = go(n);
        if parts.last().is_none_or(|l| !same(l.1, e)) { parts.push((n, e)) }
    }
    // So the first one may only go on with what the last one began.
    if parts.len() > 1 && same(parts[0].1, parts[parts.len() - 1].1) { parts.remove(0); }
    let len = parts.len();
    if len < few { return None }
    let wide = |i: usize| cut(parts[(i + 1) % len].0.wrapping_sub(parts[i].0));
    let most = (0..len).max_by_key(|&i| wide(i))?;
    let from = parts[(most + 1) % len].0;
    let width = cut(parts[most].0.wrapping_sub(from));
    if !is_dense(width, len) { return None }
    let mut to = Vec::with_capacity(width as usize);
    for j in 1..len { let i = (most + j) % len; for _ in 0..wide(i) { to.push(parts[i].1) } }
    Some(Plan { from, to, other: parts[most].1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plan leads every number to where the tests lead it, at both ends of the type too.
    #[test]
    fn plans_lead_to_the_same() {
        let (mut x, mut made, mut around) = (7u32, 0, 0);
        let mut next = |n: u32| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 16) % n };
        for round in 0..4000 {
            let signed = round % 2 == 0;
            let (first, count) = (next(256) as u64, 10 + next(30));
            // One after another, as `match` tries them.
            let tests: Vec<Test> = (0..count).map(|i| {
                let op = [CmpOp::Eq, CmpOp::Eq, CmpOp::Eq, CmpOp::Lt, CmpOp::Ge][next(if round % 3 == 0 { 5 } else { 3 }) as usize];
                let add = if next(9) == 0 { next(256) as u64 } else { 0 };
                Test { bits: 8, add, op, signed, c: first.wrapping_add((i * 2 + next(3)) as u64) }
            }).collect();
            let go = |n: u64| tests.iter().position(|t| t.holds(n)).map_or(99, |i| i % 7);
            let mut borders = vec![];
            for t in &tests { t.borders(&mut borders) }
            let Some(plan) = plan(16, 8, &mut borders, go, |a, b| a == b) else { continue };
            made += 1;
            around += (plan.from as usize + plan.to.len() > 256) as u32;
            for n in 0..256u64 {
                let at = (n.wrapping_sub(plan.from) & 255) as usize;
                assert_eq!(*plan.to.get(at).unwrap_or(&plan.other), go(n), "{n} of {plan:?}");
            }
        }
        assert!(around > 100, "only {around} go around");
        assert!(made > 1000, "only {made} have a plan");
    }

    /// Where a table is, `few` borders are near to each other.
    #[test]
    fn no_plan_where_it_is_sparse() {
        let (mut x, mut sparse, mut made) = (3u32, 0, 0);
        let mut next = |n: u32| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 16) % n };
        for _ in 0..4000 {
            let (few, most) = (5 + next(12) as usize, 1 + next(100));
            let mut n = next(1 << 16) as u64;
            let mut borders: Vec<u64> = (0..few as u32 + next(40)).map(|_| { n = n + 1 + next(most) as u64 & 0xFFFF; n }).collect();
            let all = { let mut b = borders.clone(); b.sort_unstable(); b.dedup(); b };
            let go = |n: u64| all.partition_point(|b| *b <= n) % all.len();
            let plan = plan(few, 16, &mut borders, go, |a, b| a == b);
            if is_sparse(few, 16, &all) { sparse += 1; assert!(plan.is_none(), "{few}: {all:?}") }
            made += plan.is_some() as u32;
        }
        assert!(sparse > 100 && made > 100, "{sparse} {made}");
    }

    /// However long a row of tests is, and however deep a tree, each test is looked at a few times.
    #[test]
    fn long_rows_cost_little() {
        for halves in [false, true] {
            let (n, mut looks, mut tree) = (20_000usize, 0, Tree::default());
            let mut as_bad = vec![false; n];
            for root in 0..n {
                if as_bad[root] { continue }
                tree.root();
                let (mut all, mut i) = (vec![root], 0);
                while i < all.len() {
                    let next = if halves { [2 * all[i] + 1, 2 * all[i] + 2] } else { [all[i] + 1, n] };
                    if tree.goes_on(i) { for s in next { if s < n { all.push(s); tree.add(i) } } }
                    i += 1;
                }
                looks += all.len();
                for i in tree.as_bad(false) { as_bad[all[i]] = true }
            }
            assert!(looks < 20 * n, "{looks}");
        }
    }
}
