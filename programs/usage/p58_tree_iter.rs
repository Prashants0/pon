struct BstNode<T> {
    val: T,
    left: Option<Box<BstNode<T>>>,
    right: Option<Box<BstNode<T>>>,
}

struct Bst<T> {
    root: Option<Box<BstNode<T>>>,
    len: usize,
}

impl<T: Ord> Bst<T> {
    fn new() -> Self {
        Self { root: None, len: 0 }
    }

    fn insert(&mut self, val: T) -> bool {
        let mut cur = &mut self.root;
        while let Some(node) = cur {
            match val.cmp(&node.val) {
                std::cmp::Ordering::Less => cur = &mut node.left,
                std::cmp::Ordering::Greater => cur = &mut node.right,
                std::cmp::Ordering::Equal => return false,
            }
        }
        *cur = Some(Box::new(BstNode { val, left: None, right: None }));
        self.len += 1;
        true
    }

    fn iter(&self) -> InOrderIter<'_, T> {
        let mut it = InOrderIter { stack: Vec::new() };
        it.push_left(self.root.as_deref());
        it
    }

    fn range_sum(&self, lo: &T, hi: &T) -> Vec<&T> {
        self.iter().filter(|&v| v >= lo && v <= hi).collect()
    }
}

struct InOrderIter<'a, T> {
    stack: Vec<&'a BstNode<T>>,
}

impl<'a, T> InOrderIter<'a, T> {
    fn push_left(&mut self, mut node: Option<&'a BstNode<T>>) {
        while let Some(n) = node {
            self.stack.push(n);
            node = n.left.as_deref();
        }
    }
}

impl<'a, T> Iterator for InOrderIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.stack.pop()?;
        self.push_left(node.right.as_deref());
        Some(&node.val)
    }
}

fn main() {
    let mut tree = Bst::new();
    for x in [50, 30, 70, 20, 40, 60, 80, 35, 45, 70, 20] {
        tree.insert(x);
    }
    let sorted: Vec<i32> = tree.iter().copied().collect();
    println!("len={} sorted={sorted:?}", tree.len);
    println!("range [35..=70] = {:?}", tree.range_sum(&35, &70));
    println!("sum = {}", tree.iter().copied().sum::<i32>());

    let mut words = Bst::new();
    for w in ["delta", "alpha", "echo", "bravo", "charlie"] {
        words.insert(w);
    }
    let ordered: Vec<&str> = words.iter().copied().collect();
    println!("words = {}", ordered.join(", "));
}
