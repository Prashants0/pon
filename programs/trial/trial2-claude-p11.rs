//! A generic binary search tree with removal, an in-order iterator and shape checks.

use std::cmp::Ordering;
use std::fmt::Display;

type Link<T> = Option<Box<Node<T>>>;

#[derive(Debug)]
struct Node<T> {
    value: T,
    left: Link<T>,
    right: Link<T>,
}

#[derive(Debug)]
struct Tree<T> {
    root: Link<T>,
    len: usize,
}

impl<T: Ord> Tree<T> {
    fn new() -> Self {
        Tree { root: None, len: 0 }
    }

    /// Finds the link that holds `value`, or the empty link where it belongs.
    fn link_mut(&mut self, value: &T) -> &mut Link<T> {
        let mut link = &mut self.root;
        while link.as_ref().is_some_and(|node| node.value != *value) {
            let node = link.as_mut().expect("the loop condition saw a node");
            link = if *value < node.value { &mut node.left } else { &mut node.right };
        }
        link
    }

    /// Returns false when the value was already there.
    fn insert(&mut self, value: T) -> bool {
        let link = self.link_mut(&value);
        if link.is_some() {
            return false;
        }
        *link = Some(Box::new(Node { value, left: None, right: None }));
        self.len += 1;
        true
    }

    fn remove(&mut self, value: &T) -> Option<T> {
        let link = self.link_mut(value);
        let mut node = link.take()?;
        *link = match (node.left.take(), node.right.take()) {
            (None, child) | (child, None) => child,
            (left, mut right) => {
                // The smallest value on the right takes the place of the removed one.
                let mut successor = take_min(&mut right)?;
                successor.left = left;
                successor.right = right;
                Some(successor)
            }
        };
        self.len -= 1;
        Some(node.value)
    }

    fn contains(&self, value: &T) -> bool {
        let mut link = &self.root;
        while let Some(node) = link {
            link = match value.cmp(&node.value) {
                Ordering::Less => &node.left,
                Ordering::Greater => &node.right,
                Ordering::Equal => return true,
            };
        }
        false
    }

    fn height(&self) -> usize {
        fn height<T>(link: &Link<T>) -> usize {
            link.as_ref().map_or(0, |node| 1 + height(&node.left).max(height(&node.right)))
        }
        height(&self.root)
    }

    /// The order must be strict and the stored length must be right.
    fn is_valid(&self) -> bool {
        self.iter().is_sorted_by(|a, b| a < b) && self.iter().count() == self.len
    }

    fn iter(&self) -> Iter<'_, T> {
        let mut iter = Iter { stack: Vec::new() };
        iter.descend(&self.root);
        iter
    }
}

/// Cuts the leftmost node out of a subtree; its right child moves up.
fn take_min<T>(mut link: &mut Link<T>) -> Link<T> {
    while link.as_ref().is_some_and(|node| node.left.is_some()) {
        link = &mut link.as_mut().expect("the loop condition saw a node").left;
    }
    let mut node = link.take()?;
    *link = node.right.take();
    Some(node)
}

/// Holds the nodes whose value and right side are still to come.
struct Iter<'a, T> {
    stack: Vec<&'a Node<T>>,
}

impl<'a, T> Iter<'a, T> {
    fn descend(&mut self, mut link: &'a Link<T>) {
        while let Some(node) = link {
            self.stack.push(node);
            link = &node.left;
        }
    }
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        let node = self.stack.pop()?;
        self.descend(&node.right);
        Some(&node.value)
    }
}

impl<T: Ord> FromIterator<T> for Tree<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let mut tree = Tree::new();
        for value in values {
            tree.insert(value);
        }
        tree
    }
}

fn describe<T: Ord + Display>(label: &str, tree: &Tree<T>) {
    let values: Vec<String> = tree.iter().map(T::to_string).collect();
    println!("{label:<17} len {:>2}, height {}, valid {}: {}", tree.len, tree.height(), tree.is_valid(), values.join(" "));
}

fn main() {
    let mut numbers: Tree<i32> = [50, 30, 70, 20, 40, 60, 80, 35, 45, 65, 30].into_iter().collect();
    describe("start", &numbers);
    for (value, case) in [(20, "leaf"), (60, "one child"), (30, "two children"), (50, "root"), (99, "missing")] {
        let removed = numbers.remove(&value).is_some();
        describe(&format!("- {value} {case}"), &numbers);
        assert!(removed == (value != 99) && !numbers.contains(&value));
    }

    let words = "the quick brown fox jumps over the lazy dog and runs away";
    let mut tree: Tree<&str> = words.split(' ').collect();
    describe("words", &tree);
    tree.remove(&"the");
    describe("without 'the'", &tree);
    println!("first word after 'g': {:?}", tree.iter().find(|word| **word > "g"));

    println!("Shapes of 1000 values:");
    let mixed: Tree<u32> = (0..1000).map(|i| i * 617 % 1009).collect();
    let sorted: Tree<u32> = (0..1000).collect();
    for (label, mut tree) in [("mixed", mixed), ("sorted", sorted)] {
        let before = tree.height();
        let removed = (0..1000).step_by(3).filter_map(|value| tree.remove(&value)).count();
        let sum: u32 = tree.iter().sum();
        println!("{label:<7} height {before:>4}, after {removed} removals {:>3}, sum {sum}, valid {}", tree.height(), tree.is_valid());
    }
}
