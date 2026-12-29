type Link<T> = Option<Box<Node<T>>>;

struct Node<T> {
    key: T,
    left: Link<T>,
    right: Link<T>,
}

struct Tree<T>(Link<T>);

impl<T: Ord> Tree<T> {
    fn insert(&mut self, value: T) -> bool {
        let mut link = &mut self.0;
        while let Some(node) = link {
            link = match value.cmp(&node.key) {
                std::cmp::Ordering::Less => &mut node.left,
                std::cmp::Ordering::Greater => &mut node.right,
                std::cmp::Ordering::Equal => return false,
            };
        }
        *link = Some(Box::new(Node {
            key: value,
            left: None,
            right: None,
        }));
        true
    }

    fn remove(&mut self, value: &T) -> bool {
        let mut link = &mut self.0;
        loop {
            let Some(node) = link.as_ref() else {
                return false;
            };
            match value.cmp(&node.key) {
                std::cmp::Ordering::Less => link = &mut link.as_mut().unwrap().left,
                std::cmp::Ordering::Greater => link = &mut link.as_mut().unwrap().right,
                std::cmp::Ordering::Equal => break,
            }
        }
        let mut node = link.take().unwrap();
        *link = if node.left.is_none() {
            node.right
        } else if node.right.is_none() {
            node.left
        } else {
            node.key = take_min(&mut node.right);
            Some(node)
        };
        true
    }
}

fn take_min<T>(link: &mut Link<T>) -> T {
    let node = link.as_mut().unwrap();
    if node.left.is_some() {
        return take_min(&mut node.left);
    }
    let smallest = link.take().unwrap();
    *link = smallest.right;
    smallest.key
}

struct InOrder<'a, T> {
    pending: Vec<&'a Node<T>>,
    current: Option<&'a Node<T>>,
}

impl<'a, T> Iterator for InOrder<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(node) = self.current {
            self.pending.push(node);
            self.current = node.left.as_deref();
        }
        let node = self.pending.pop()?;
        self.current = node.right.as_deref();
        Some(&node.key)
    }
}

#[derive(Default)]
struct Shape {
    count: usize,
    height: usize,
    leaves: usize,
}

fn inspect<T: Ord>(link: &Link<T>, low: Option<&T>, high: Option<&T>) -> Shape {
    let Some(node) = link else {
        return Shape::default();
    };
    assert!(low.is_none_or(|x| x < &node.key));
    assert!(high.is_none_or(|x| x > &node.key));
    let left = inspect(&node.left, low, Some(&node.key));
    let right = inspect(&node.right, Some(&node.key), high);
    Shape {
        count: 1 + left.count + right.count,
        height: 1 + left.height.max(right.height),
        leaves: (left.leaves + right.leaves).max(1),
    }
}

fn main() {
    let mut tree = Tree(None);
    for n in [8, 3, 10, 1, 6, 14, 4, 7, 13] {
        assert!(tree.insert(n));
    }
    assert!(!tree.insert(6));
    for n in [99, 1, 14, 8, 3, 10, 6, 7, 4, 13] {
        let removed = tree.remove(&n);
        assert_eq!(removed, n != 99);
        let shape = inspect(&tree.0, None, None);
        let keys: Vec<_> = tree.iter().copied().collect();
        assert_eq!(shape.count, keys.len());
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        println!(
            "remove {n:2}: {removed:5} height {} leaves {} {keys:?}",
            shape.height, shape.leaves
        );
    }
    assert!(tree.0.is_none());
}

impl<T> Tree<T> {
    fn iter(&self) -> InOrder<'_, T> {
        InOrder {
            pending: Vec::new(),
            current: self.0.as_deref(),
        }
    }
}
