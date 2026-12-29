#[derive(Clone, Debug)]
enum Tree {
    Leaf(i64),
    Branch(Box<Tree>, Box<Tree>),
}
impl From<i64> for Tree {
    fn from(n: i64) -> Self {
        Self::Leaf(n)
    }
}
impl Tree {
    fn build(values: &[i64]) -> Self {
        match values {
            [] => panic!("empty tree"),
            [x] => Self::from(*x),
            _ => {
                let (left, right) = values.split_at(values.len() / 2);
                Self::Branch(
                    Box::new(Self::build(left)),
                    Box::new(Self::build(right)),
                )
            }
        }
    }
    fn leaves(&self, out: &mut Vec<i64>) {
        match self {
            Self::Leaf(n) => out.push(*n),
            Self::Branch(a, b) => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }
    fn depth(&self) -> usize {
        match self {
            Self::Leaf(_) => 0,
            Self::Branch(a, b) => 1 + a.depth().max(b.depth()),
        }
    }
    fn mirrored(&self) -> Self {
        match self {
            Self::Leaf(x) => Self::Leaf(*x),
            Self::Branch(a, b) => Self::Branch(
                Box::new(b.mirrored()),
                Box::new(a.mirrored()),
            ),
        }
    }
    fn map<F: Fn(i64) -> i64>(&self, f: &F) -> Self {
        match self {
            Self::Leaf(x) => Self::Leaf(f(*x)),
            Self::Branch(a, b) => {
                Self::Branch(Box::new(a.map(f)), Box::new(b.map(f)))
            }
        }
    }

    fn score(&self) -> usize {
        self.sorted().1
    }
    fn sorted(&self) -> (Vec<i64>, usize) {
        match self {
            Self::Leaf(x) => (vec![*x], 0),
            Self::Branch(a, b) => {
                let (l, lc) = a.sorted();
                let (r, rc) = b.sorted();
                let mut result = Vec::with_capacity(l.len() + r.len());
                let mut count = lc + rc;
                let mut i = 0;
                for item in r {
                    while i < l.len() && l[i] <= item {
                        result.push(l[i]);
                        i += 1;
                    }
                    count += l.len() - i;
                    result.push(item);
                }
                result.extend_from_slice(&l[i..]);
                (result, count)
            }
        }
    }
}
fn analyze(t: &Tree) {
    let mut values = vec![];
    t.leaves(&mut values);
    println!("{} leaves, depth {}", values.len(), t.depth());
    println!("score {:?}", t.score());
    println!("reversed {:?}", t.mirrored().score());
}
fn main() {
    let values: Vec<i64> =
        (0..127).map(|i| i * 37 % 101 - 50).collect();
    for len in [1, 4, 7, 16, 63, 127] {
        let t = Tree::build(&values[..len]);
        analyze(&t);
        analyze(&t.map(&|x| x.abs()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let data = [2, 9, 1, 8, 5];
        let t = Tree::build(&data);
        let mut v = Vec::new();
        t.leaves(&mut v);
        assert_eq!(v, data);
    }
    #[test]
    fn reversal() {
        let data = [7, 4, 8];
        let t = Tree::build(&data);
        let mut v = Vec::new();
        t.mirrored().leaves(&mut v);
        assert_eq!(v, [8, 4, 7]);
        assert_eq!(t.mirrored().mirrored().score(), t.score());
    }
    #[test]
    fn identity() {
        let t = Tree::build(&[1, 2, 3, 4]);
        assert_eq!(t.depth(), 2);
        assert_eq!(t.map(&|n| n).score(), t.score());
    }
    #[test]
    fn leaf() {
        let t = Tree::from(9);
        assert_eq!(t.depth(), 0);
        let mut result = vec![];
        t.map(&|x| x + 1).leaves(&mut result);
        assert_eq!(result, [10]);
    }

    #[test]
    fn blank_destination() {
        let mut values = Vec::new();
        let t = Tree::build(&[3, 4]);
        t.leaves(&mut values);
        t.leaves(&mut values);
        assert_eq!(values, [3, 4, 3, 4]);
    }

    #[test]
    fn balanced_depth() {
        for k in 0..8 {
            let n = 1 << k;
            let t = Tree::build(&vec![1; n]);
            assert_eq!(t.depth(), k);
            assert_eq!(t.mirrored().depth(), k);
        }
    }

    #[test]
    fn map_composition() {
        let t = Tree::build(&[3, 4, 5, 6]);
        let first = t.map(&|x| x + 1);
        let second = first.map(&|x| x * 2);
        let both = t.map(&|x| (x + 1) * 2);
        assert_eq!(second.score(), both.score());
        let mut values = Vec::new();
        second.leaves(&mut values);
        assert_eq!(values, [8, 10, 12, 14]);
    }
}
