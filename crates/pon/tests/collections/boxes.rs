//! Lists and trees of `Box`, changed at random and compared with a `Vec`.
const SEEDS: u64 = 1;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

// -------------------------------------------- A list

#[derive(Debug, Clone, PartialEq)]
struct Node<T> { value: T, next: Option<Box<Node<T>>> }
#[derive(Debug, Clone, PartialEq)]
struct List<T> { head: Option<Box<Node<T>>>, len: usize }

impl<T: Clone + PartialEq + std::fmt::Debug> List<T> {
    fn new() -> Self { List { head: None, len: 0 } }
    fn push_front(&mut self, value: T) { let next = self.head.take(); self.head = Some(Box::new(Node { value, next })); self.len += 1; }
    fn pop_front(&mut self) -> Option<T> { self.head.take().map(|n| { self.head = n.next; self.len -= 1; n.value }) }
    fn push_back(&mut self, value: T) {
        let mut at = &mut self.head;
        while let Some(n) = at { at = &mut n.next; }
        *at = Some(Box::new(Node { value, next: None }));
        self.len += 1;
    }
    fn insert(&mut self, i: usize, value: T) {
        let mut at = &mut self.head;
        for _ in 0..i { at = &mut at.as_mut().unwrap().next; }
        let next = at.take();
        *at = Some(Box::new(Node { value, next }));
        self.len += 1;
    }
    fn remove(&mut self, i: usize) -> T {
        let mut at = &mut self.head;
        for _ in 0..i { at = &mut at.as_mut().unwrap().next; }
        let node = at.take().unwrap();
        *at = node.next;
        self.len -= 1;
        node.value
    }
    fn reverse(&mut self) {
        let mut done = None;
        let mut rest = self.head.take();
        while let Some(mut n) = rest { rest = n.next.take(); n.next = done; done = Some(n); }
        self.head = done;
    }
    fn get(&self, i: usize) -> Option<&T> {
        let mut at = self.head.as_deref();
        for _ in 0..i { at = at?.next.as_deref(); }
        at.map(|n| &n.value)
    }
    fn set(&mut self, i: usize, value: T) -> Option<T> {
        let mut at = self.head.as_deref_mut();
        for _ in 0..i { at = at?.next.as_deref_mut(); }
        at.map(|n| std::mem::replace(&mut n.value, value))
    }
    fn to_vec(&self) -> Vec<T> {
        let mut out = vec![];
        let mut at = &self.head;
        while let Some(n) = at { out.push(n.value.clone()); at = &n.next; }
        out
    }
}

fn lists(rng: &mut Rng) {
    let mut list: List<String> = List::new();
    let mut plain: Vec<String> = vec![];
    for step in 0..400 {
        let word = format!("w{}", rng.below(1000));
        match rng.below(9) {
            0 | 1 => { list.push_front(word.clone()); plain.insert(0, word); }
            2 | 3 => { list.push_back(word.clone()); plain.push(word); }
            4 => { let i = rng.below(plain.len() + 1); list.insert(i, word.clone()); plain.insert(i, word); }
            5 => { let gone = if plain.is_empty() { None } else { Some(plain.remove(0)) }; assert_eq!(list.pop_front(), gone); }
            6 if !plain.is_empty() => { let i = rng.below(plain.len()); assert_eq!(list.remove(i), plain.remove(i)); }
            7 => { list.reverse(); plain.reverse(); }
            _ => {
                let i = rng.below(plain.len() + 2);
                assert_eq!(list.get(i), plain.get(i));
                let old = plain.get_mut(i).map(|x| std::mem::replace(x, word.clone()));
                assert_eq!(list.set(i, word), old);
            }
        }
        assert_eq!(list.len, plain.len());
        if step % 20 == 0 {
            assert_eq!(list.to_vec(), plain);
            let copy = list.clone();
            assert!(copy == list);
            list = copy;
        }
    }
    println!("list {} {:?}", list.len, list.head.as_ref().map(|n| &n.value));
}

// -------------------------------------------- A search tree

#[derive(Debug, Default, Clone)]
struct Tree { root: Link }
type Link = Option<Box<Leaf>>;
#[derive(Debug, Clone)]
struct Leaf { key: i32, value: String, left: Link, right: Link }

impl Tree {
    fn insert(&mut self, key: i32, value: String) -> Option<String> {
        let mut at = &mut self.root;
        while let Some(n) = at {
            if key == n.key { return Some(std::mem::replace(&mut n.value, value)); }
            at = if key < n.key { &mut n.left } else { &mut n.right };
        }
        *at = Some(Box::new(Leaf { key, value, left: None, right: None }));
        None
    }
    fn remove(&mut self, key: i32) -> Option<String> {
        let (root, gone) = removed(self.root.take(), key);
        self.root = root;
        gone
    }
}
fn removed(link: Link, key: i32) -> (Link, Option<String>) {
    let Some(mut n) = link else { return (None, None) };
    if key < n.key {
        let (left, gone) = removed(n.left.take(), key);
        n.left = left;
        (Some(n), gone)
    } else if key > n.key {
        let (right, gone) = removed(n.right.take(), key);
        n.right = right;
        (Some(n), gone)
    } else {
        // Its parts go different ways.
        let Leaf { value, left, right, .. } = *n;
        let rest = match (left, right) {
            (None, x) | (x, None) => x,
            (Some(l), Some(r)) => { let (mut first, r) = smallest(r); first.left = Some(l); first.right = r; Some(first) }
        };
        (rest, Some(value))
    }
}
fn smallest(mut n: Box<Leaf>) -> (Box<Leaf>, Link) {
    match n.left.take() {
        None => { let right = n.right.take(); (n, right) }
        Some(l) => { let (first, left) = smallest(l); n.left = left; (first, Some(n)) }
    }
}
fn walk(link: &Link, out: &mut Vec<(i32, String)>) {
    if let Some(n) = link { walk(&n.left, out); out.push((n.key, n.value.clone())); walk(&n.right, out); }
}
fn depth(link: &Link) -> usize { link.as_ref().map_or(0, |n| 1 + depth(&n.left).max(depth(&n.right))) }

fn trees(rng: &mut Rng) {
    let mut tree = Tree::default();
    let mut plain: Vec<(i32, String)> = vec![];
    for step in 0..600 {
        let key = rng.below(80) as i32;
        let found = plain.binary_search_by_key(&key, |p| p.0);
        if rng.below(5) < 3 {
            let value = format!("v{step}");
            let old = match found {
                Ok(i) => Some(std::mem::replace(&mut plain[i].1, value.clone())),
                Err(i) => { plain.insert(i, (key, value.clone())); None }
            };
            assert_eq!(tree.insert(key, value), old);
        } else {
            let old = found.ok().map(|i| plain.remove(i).1);
            assert_eq!(tree.remove(key), old);
        }
        if step % 25 == 0 { let mut all = vec![]; walk(&tree.clone().root, &mut all); assert_eq!(all, plain); }
    }
    println!("tree {} {}", plain.len(), depth(&tree.root));
}

// -------------------------------------------- Expressions

#[derive(Debug, Clone, PartialEq)]
enum Expr { Num(i64), Var(String), Neg(Box<Expr>), Bin(Box<Expr>, char, Box<Expr>), Let { name: String, value: Box<Expr>, body: Box<Expr> } }
use Expr::*;

fn made(rng: &mut Rng, deep: u32) -> Expr {
    match if deep == 0 { rng.below(2) } else { rng.below(6) } {
        0 => Num(rng.below(10) as i64),
        1 => Var(["x", "y", "z"][rng.below(3)].to_string()),
        2 => Neg(Box::new(made(rng, deep - 1))),
        3 => Let { name: ["x", "y"][rng.below(2)].to_string(), value: Box::new(made(rng, deep - 1)), body: Box::new(made(rng, deep - 1)) },
        _ => Bin(Box::new(made(rng, deep - 1)), ['+', '-', '*'][rng.below(3)], Box::new(made(rng, deep - 1))),
    }
}
fn eval(e: &Expr, vars: &mut Vec<(String, i64)>) -> Result<i64, String> {
    Ok(match e {
        Num(n) => *n,
        Var(v) => vars.iter().rev().find(|x| x.0 == *v).map(|x| x.1).ok_or_else(|| format!("no {v}"))?,
        Neg(e) => eval(e, vars)?.wrapping_neg(),
        Bin(a, op, b) => {
            let (a, b) = (eval(a, vars)?, eval(b, vars)?);
            match op { '+' => a.wrapping_add(b), '-' => a.wrapping_sub(b), _ => a.wrapping_mul(b) }
        }
        Let { name, value, body } => {
            let value = eval(value, vars)?;
            vars.push((name.clone(), value));
            let r = eval(body, vars);
            vars.pop();
            r?
        }
    })
}
/// Takes the whole thing apart.
fn simple(e: Expr) -> Expr {
    match e {
        Neg(e) => match simple(*e) { Num(n) => Num(n.wrapping_neg()), Neg(e) => *e, e => Neg(Box::new(e)) },
        Bin(a, op, b) => match (simple(*a), op, simple(*b)) {
            (Num(a), '+', Num(b)) => Num(a.wrapping_add(b)),
            (Num(a), '*', Num(b)) => Num(a.wrapping_mul(b)),
            (Num(0), '+', e) | (e, '+' | '-', Num(0)) | (Num(1), '*', e) | (e, '*', Num(1)) => e,
            (a, op, b) => Bin(Box::new(a), op, Box::new(b)),
        },
        Let { name, value, body } => {
            let value = Box::new(simple(*value));
            if let Var(v) = &*body { if *v == name { return *value; } }
            Let { name, value, body: Box::new(simple(*body)) }
        }
        e => e,
    }
}
fn size(e: &Expr) -> usize { match e { Num(_) | Var(_) => 1, Neg(e) => 1 + size(e), Bin(a, _, b) | Let { value: a, body: b, .. } => 1 + size(a) + size(b) } }

fn expressions(rng: &mut Rng) {
    for i in 0..60 {
        let e = made(rng, 6);
        let mut vars = vec![("x".to_string(), 3), ("y".to_string(), -7), ("z".to_string(), 100)];
        let (value, before) = (eval(&e, &mut vars), size(&e));
        let copy = e.clone();
        assert!(copy == e);
        let e = simple(e);
        assert_eq!(eval(&e, &mut vars), value);
        if i % 20 == 0 { println!("{value:?} {before} {} {}", size(&e), format!("{copy:?}").len()); }
    }
}

/// Moved in some ways only, so that whether it must be freed is only known while running.
fn sometimes(rng: &mut Rng) {
    let mut kept = vec![];
    let mut total = 0;
    for i in 0..200 {
        let mut pair = Box::new((format!("a{i}"), format!("b{i}"), Box::new(i)));
        if rng.below(2) == 0 { kept.push(pair.0); if rng.below(2) == 0 { pair.0 = String::from("new"); total += pair.0.len(); } }
        if rng.below(3) == 0 { let inner = pair.2; total += *inner; continue; }
        if rng.below(3) == 0 { drop(pair.1); } else { total += pair.1.len(); }
        if rng.below(4) == 0 { pair = Box::new((String::new(), String::from("x"), Box::new(1))); total += *pair.2; }
        if kept.len() > 20 { kept.clear(); }
    }
    println!("{total} {:?}", kept.last());
}

fn main() {
    for seed in 1..=SEEDS {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        lists(&mut rng);
        trees(&mut rng);
        expressions(&mut rng);
        sometimes(&mut rng);
    }
}
