//! A generic graph with searches, topological order, components and a spanning tree.
use std::cmp::Reverse;
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet, BinaryHeap, HashSet, VecDeque};
use std::fmt::{Debug, Display};
use std::ops::Add;

pub trait Weight: Copy + Ord + Default + Add<Output = Self> {}
impl<T: Copy + Ord + Default + Add<Output = T>> Weight for T {}

#[derive(Debug, Clone)]
pub struct Graph<N, W> { edges: BTreeMap<N, BTreeMap<N, W>>, directed: bool }

#[derive(Debug)]
pub struct Path<N, W> { pub nodes: Vec<N>, pub cost: W }

#[derive(Debug, PartialEq)]
pub struct Cycle<N>(pub N);

struct Union { parent: Vec<usize>, size: Vec<usize> }
impl Union {
    fn new(n: usize) -> Self { Union { parent: (0..n).collect(), size: vec![1; n] } }
    fn find(&mut self, x: usize) -> usize { if self.parent[x] != x { let r = self.find(self.parent[x]); self.parent[x] = r; } self.parent[x] }
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b { return false }
        if self.size[a] < self.size[b] { std::mem::swap(&mut a, &mut b); }
        self.parent[b] = a;
        self.size[a] += self.size[b];
        true
    }
}

impl<N: Ord + Clone, W: Weight> Graph<N, W> {
    pub fn directed() -> Self { Graph { edges: BTreeMap::new(), directed: true } }
    pub fn undirected() -> Self { Self { directed: false, ..Self::directed() } }
    pub fn link(&mut self, a: N, b: N, w: W) -> &mut Self {
        if !self.directed { self.edges.entry(b.clone()).or_default().insert(a.clone(), w); }
        self.edges.entry(b.clone()).or_default();
        self.edges.entry(a).or_default().insert(b, w);
        self
    }
    pub fn neighbours<'g>(&'g self, n: &N) -> impl Iterator<Item = (&'g N, W)> + 'g { self.edges.get(n).into_iter().flatten().map(|(n, w)| (n, *w)) }
    pub fn shortest(&self, from: &N, to: &N) -> Option<Path<N, W>> {
        let mut best: BTreeMap<&N, (W, Option<&N>)> = BTreeMap::new();
        let (from, _) = self.edges.get_key_value(from)?;
        let mut heap = BinaryHeap::from([Reverse((W::default(), from))]);
        best.insert(from, (W::default(), None));
        while let Some(Reverse((cost, node))) = heap.pop() {
            if node == to {
                let mut nodes = vec![node.clone()];
                let mut at = node;
                while let Some((_, Some(p))) = best.get(at) { nodes.push((*p).clone()); at = p; }
                nodes.reverse();
                return Some(Path { nodes, cost });
            }
            if cost > best[node].0 { continue }
            for (next, w) in self.neighbours(node) {
                let total = cost + w;
                match best.entry(next) {
                    Entry::Occupied(e) if e.get().0 <= total => continue,
                    Entry::Occupied(mut e) => { e.insert((total, Some(node))); }
                    Entry::Vacant(e) => { e.insert((total, Some(node))); }
                }
                heap.push(Reverse((total, next)));
            }
        }
        None
    }
    pub fn breadth_first<'g>(&'g self, start: &'g N) -> impl Iterator<Item = (&'g N, usize)> + 'g {
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, 0)]);
        std::iter::from_fn(move || {
            let (n, depth) = queue.pop_front()?;
            queue.extend(self.neighbours(n).filter(|(m, _)| seen.insert(*m)).map(|(m, _)| (m, depth + 1)));
            Some((n, depth))
        })
    }
    pub fn order(&self) -> Result<Vec<&N>, Cycle<N>> {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark { Open, Done }
        fn visit<'g, N: Ord + Clone, W: Weight>(g: &'g Graph<N, W>, n: &'g N, marks: &mut BTreeMap<&'g N, Mark>, out: &mut Vec<&'g N>) -> Result<(), Cycle<N>> {
            match marks.get(n) { Some(Mark::Done) => return Ok(()), Some(Mark::Open) => return Err(Cycle(n.clone())), None => {} }
            marks.insert(n, Mark::Open);
            for (m, _) in g.neighbours(n) { visit(g, m, marks, out)?; }
            marks.insert(n, Mark::Done);
            out.push(n);
            Ok(())
        }
        let (mut marks, mut out) = (BTreeMap::new(), Vec::with_capacity(self.edges.len()));
        for n in self.edges.keys() { visit(self, n, &mut marks, &mut out)?; }
        out.reverse();
        Ok(out)
    }
    pub fn spanning_tree(&self) -> Vec<(W, &N, &N)> {
        let index: BTreeMap<&N, usize> = self.edges.keys().zip(0..).collect();
        let mut all: Vec<_> = self.edges.iter().flat_map(|(a, m)| m.iter().filter(move |(b, _)| a < *b).map(move |(b, w)| (*w, a, b))).collect();
        all.sort_unstable();
        let mut u = Union::new(index.len());
        all.retain(|(_, a, b)| u.join(index[a], index[b]));
        all
    }
}

fn show<N: Display, W: Debug>(p: Option<Path<N, W>>) -> String {
    p.map_or_else(|| "no way".to_string(), |Path { nodes, cost }| format!("{} ({cost:?})", nodes.iter().map(N::to_string).collect::<Vec<_>>().join(" -> ")))
}

fn main() {
    let mut roads: Graph<&str, u32> = Graph::undirected();
    roads.link("Bern", "Basel", 100).link("Bern", "Zürich", 125).link("Basel", "Zürich", 87).link("Zürich", "Chur", 120).link("Bern", "Sion", 153).link("Oslo", "Bergen", 463);
    println!("{}", show(roads.shortest(&"Basel", &"Sion")));
    println!("{}", show(roads.shortest(&"Chur", &"Bern")));
    println!("{}", show(roads.shortest(&"Bern", &"Oslo")));
    for (n, d) in roads.breadth_first(&"Chur") { print!("{n}:{d} "); }
    println!();
    let tree = roads.spanning_tree();
    println!("{tree:?} = {}", tree.iter().map(|t| t.0).sum::<u32>());
    let mut build = Graph::directed();
    for (a, b) in [(1u8, 2u8), (1, 3), (2, 4), (3, 4), (4, 5), (0, 3)] { build.link(a, b, 1i64); }
    println!("{:?}", build.order());
    build.link(5, 2, 1);
    println!("{:?}", build.order().unwrap_err());
    let mut seen = HashSet::new();
    let mut parts = 0;
    for n in roads.edges.keys() { if !seen.contains(n) { parts += 1; seen.extend(roads.breadth_first(n).map(|(m, _)| *m)); } }
    println!("{parts} parts of {} towns", seen.len());
}
