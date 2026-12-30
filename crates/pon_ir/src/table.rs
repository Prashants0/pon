//! A tree of comparisons of one number as a table: which numbers lead where. Shared by all that make one of a `match`.
use crate::CmpOp;

pub const MAX_TESTS: usize = 600;
const MAX_WIDTH: u64 = 2048;
/// Is a table for so many numbers small enough, if so many parts lead somewhere?
pub fn is_dense(width: u64, parts: usize) -> bool { width <= MAX_WIDTH && width <= 10 * parts as u64 }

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
        for n in [0, 1 << (self.bits - 1), self.c, self.c.wrapping_add(1)] { all.push(self.cut(n.wrapping_sub(self.add))) }
    }
}

/// Where `from`, `from + 1` and so on lead to. All other numbers go to `other`.
#[derive(Debug)]
pub struct Plan<E> { pub from: u64, pub to: Vec<E>, pub other: E }

/// `go`: where a number leads to. None if comparing is as good, which it is for fewer than `few` parts.
pub fn plan<E: Copy>(few: usize, bits: u32, borders: &mut Vec<u64>, go: impl Fn(u64) -> E, same: impl Fn(E, E) -> bool) -> Option<Plan<E>> {
    borders.sort_unstable();
    borders.dedup();
    // The numbers are a circle.
    let mut parts: Vec<(u64, E)> = vec![];
    for &n in &*borders {
        let e = go(n);
        if parts.last().is_none_or(|l| !same(l.1, e)) { parts.push((n, e)) }
    }
    // So the first one may only go on with what the last one began.
    if parts.len() > 1 && same(parts[0].1, parts[parts.len() - 1].1) { parts.remove(0); }
    let len = parts.len();
    if len < few { return None }
    let cut = |n: u64| n & u64::MAX >> (64 - bits);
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
}
