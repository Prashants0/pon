use std::cmp::Ordering;

struct Node<T> {
    val: T,
    left: Option<Box<Node<T>>>,
    right: Option<Box<Node<T>>>,
}

struct Bst<T> {
    root: Option<Box<Node<T>>>,
}

impl<T: Ord> Bst<T> {
    fn new() -> Self { Self { root: None } }

    fn insert(&mut self, val: T) -> bool {
        let mut cur = &mut self.root;
        while let Some(node) = cur {
            match val.cmp(&node.val) {
                Ordering::Less => cur = &mut node.left,
                Ordering::Greater => cur = &mut node.right,
                Ordering::Equal => return false,
            }
        }
        *cur = Some(Box::new(Node { val, left: None, right: None }));
        true
    }

    fn remove(&mut self, target: &T) -> bool {
        Self::remove_node(&mut self.root, target)
    }

    fn remove_node(slot: &mut Option<Box<Node<T>>>, target: &T) -> bool {
        let Some(node) = slot else { return false };
        match target.cmp(&node.val) {
            Ordering::Less => Self::remove_node(&mut node.left, target),
            Ordering::Greater => Self::remove_node(&mut node.right, target),
            Ordering::Equal => {
                match (node.left.take(), node.right.take()) {
                    (None, None) => *slot = None,
                    (Some(child), None) | (None, Some(child)) => *slot = Some(child),
                    (Some(left), Some(right)) => {
                        let mut right_opt = Some(right);
                        let succ = Self::take_min(&mut right_opt);
                        *slot = Some(Box::new(Node { val: succ, left: Some(left), right: right_opt }));
                    }
                }
                true
            }
        }
    }

    fn take_min(slot: &mut Option<Box<Node<T>>>) -> T {
        if slot.as_ref().unwrap().left.is_none() {
            let mut node = slot.take().unwrap();
            *slot = node.right.take();
            node.val
        } else {
            Self::take_min(&mut slot.as_mut().unwrap().left)
        }
    }

    fn iter(&self) -> InOrder<'_, T> {
        let mut it = InOrder { stack: Vec::new() };
        it.push_left(self.root.as_deref());
        it
    }

    fn stats(&self) -> (usize, usize, usize, bool, bool) {
        fn walk<T: Ord>(n: Option<&Node<T>>, lo: Option<&T>, hi: Option<&T>) -> (usize, usize, usize, bool, bool) {
            let Some(node) = n else { return (0, 0, 0, true, true) };
            let ok_bounds = lo.is_none_or(|l| node.val > *l) && hi.is_none_or(|h| node.val < *h);
            let (lc, lh, ll, lv, lb) = walk(node.left.as_deref(), lo, Some(&node.val));
            let (rc, rh, rl, rv, rb) = walk(node.right.as_deref(), Some(&node.val), hi);
            let leaves = if lc == 0 && rc == 0 { 1 } else { ll + rl };
            let balanced = lb && rb && lh.abs_diff(rh) <= 1;
            (1 + lc + rc, 1 + lh.max(rh), leaves, ok_bounds && lv && rv, balanced)
        }
        walk(self.root.as_deref(), None, None)
    }
}

struct InOrder<'a, T> { stack: Vec<&'a Node<T>> }

impl<'a, T> InOrder<'a, T> {
    fn push_left(&mut self, mut cur: Option<&'a Node<T>>) {
        while let Some(n) = cur { self.stack.push(n); cur = n.left.as_deref(); }
    }
}

impl<'a, T> Iterator for InOrder<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        let node = self.stack.pop()?;
        self.push_left(node.right.as_deref());
        Some(&node.val)
    }
}

fn report<T: Ord + std::fmt::Debug>(label: &str, tree: &Bst<T>) {
    let items: Vec<&T> = tree.iter().collect();
    let (count, height, leaves, valid, balanced) = tree.stats();
    println!("{label}:");
    println!("  in-order : {items:?}");
    println!("  shape    : nodes={count}, height={height}, leaves={leaves}, valid_bst={valid}, balanced={balanced}");
}

fn main() {
    println!("=== Generic Binary Search Tree ===");
    let mut nums = Bst::new();
    for v in [50, 30, 70, 20, 40, 60, 80, 35, 45, 70] { nums.insert(v); }
    report("Bst<i32> initial", &nums);

    let removed = [20, 40, 50, 99].map(|k| (k, nums.remove(&k)));
    println!("Removals   : {removed:?}");
    report("Bst<i32> after removals (leaf, 1/2-child, root)", &nums);

    let mut words = Bst::new();
    for w in ["mango", "apple", "pear", "fig", "kiwi", "plum", "date"] { words.insert(w); }
    report("Bst<&str> initial", &words);
    words.remove(&"mango");
    report("Bst<&str> after removing root \"mango\"", &words);
}
