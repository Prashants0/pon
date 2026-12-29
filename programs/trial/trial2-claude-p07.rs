//! Minimum spanning trees by Kruskal (with union-find) and by Prim, compared.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Edge {
    a: usize,
    b: usize,
    weight: u32,
}

struct UnionFind {
    parent: Vec<usize>,
    size: Vec<usize>,
    sets: usize,
}

impl UnionFind {
    fn new(count: usize) -> Self {
        UnionFind { parent: (0..count).collect(), size: vec![1; count], sets: count }
    }

    fn find(&mut self, mut node: usize) -> usize {
        while self.parent[node] != node {
            self.parent[node] = self.parent[self.parent[node]];
            node = self.parent[node];
        }
        node
    }

    /// Joins two sets; returns false when both nodes were already together.
    fn union(&mut self, a: usize, b: usize) -> bool {
        let (mut large, mut small) = (self.find(a), self.find(b));
        if large == small {
            return false;
        }
        if self.size[large] < self.size[small] {
            std::mem::swap(&mut large, &mut small);
        }
        self.parent[small] = large;
        self.size[large] += self.size[small];
        self.sets -= 1;
        true
    }
}

struct Graph {
    nodes: usize,
    edges: Vec<Edge>,
}

impl Graph {
    /// A grid with a few long shortcuts; the weights follow from a simple formula and often tie.
    fn grid(width: usize, height: usize) -> Self {
        let nodes = width * height;
        let weight = |a: usize, b: usize| ((a * 37 + b * 91 + a * b * 13) % 101 % 9 + 1) as u32;
        let mut edges = Vec::new();
        for a in 0..nodes {
            let right = (a % width + 1 < width).then_some(a + 1);
            let below = (a + width < nodes).then_some(a + width);
            let shortcut = (a % 5 == 0 && a + 2 * width + 3 < nodes).then_some(a + 2 * width + 3);
            edges.extend([right, below, shortcut].into_iter().flatten().map(|b| Edge { a, b, weight: weight(a, b) }));
        }
        Graph { nodes, edges }
    }

    fn kruskal(&self) -> Vec<Edge> {
        let mut sorted = self.edges.clone();
        sorted.sort_by_key(|edge| edge.weight);
        let mut sets = UnionFind::new(self.nodes);
        sorted.retain(|edge| sets.union(edge.a, edge.b));
        sorted
    }

    fn prim(&self, start: usize) -> Vec<Edge> {
        let mut neighbours = vec![Vec::new(); self.nodes];
        for &Edge { a, b, weight } in &self.edges {
            neighbours[a].push((weight, b));
            neighbours[b].push((weight, a));
        }
        let mut reached = vec![false; self.nodes];
        let mut tree = Vec::with_capacity(self.nodes.saturating_sub(1));
        let mut heap = BinaryHeap::from([Reverse((0, start, start))]);
        while let Some(Reverse((weight, node, from))) = heap.pop() {
            if std::mem::replace(&mut reached[node], true) {
                continue;
            }
            if node != from {
                tree.push(Edge { a: node.min(from), b: node.max(from), weight });
            }
            let open = neighbours[node].iter().filter(|&&(_, next)| !reached[next]);
            heap.extend(open.map(|&(weight, next)| Reverse((weight, next, node))));
        }
        tree
    }
}

fn total(tree: &[Edge]) -> u32 {
    tree.iter().map(|edge| edge.weight).sum()
}

fn is_spanning_tree(tree: &[Edge], nodes: usize) -> bool {
    let mut sets = UnionFind::new(nodes);
    tree.iter().all(|edge| sets.union(edge.a, edge.b)) && sets.sets == 1
}

fn main() {
    println!("{:>7} {:>6} {:>6} {:>8} {:>6} {:>7} {:>6}", "grid", "nodes", "edges", "kruskal", "prim", "shared", "valid");
    for (width, height) in [(3, 3), (5, 4), (8, 8), (20, 15), (40, 40)] {
        let graph = Graph::grid(width, height);
        let kruskal = graph.kruskal();
        let prim = graph.prim(graph.nodes / 2);
        assert_eq!(total(&kruskal), total(&prim), "both trees must have the same weight");

        let ends = |tree: &[Edge]| tree.iter().map(|edge| (edge.a, edge.b)).collect::<BTreeSet<_>>();
        let shared = ends(&kruskal).intersection(&ends(&prim)).count();
        let valid = is_spanning_tree(&kruskal, graph.nodes) && is_spanning_tree(&prim, graph.nodes);
        println!(
            "{:>7} {:>6} {:>6} {:>8} {:>6} {:>7} {:>6}",
            format!("{width}x{height}"),
            graph.nodes,
            graph.edges.len(),
            total(&kruskal),
            total(&prim),
            format!("{shared}/{}", kruskal.len()),
            if valid { "yes" } else { "no" },
        );
    }

    let small = Graph::grid(3, 3);
    println!("\nOrder of choice on the 3x3 grid:");
    for (k, p) in small.kruskal().iter().zip(small.prim(0)) {
        println!("  kruskal {}-{} ({:>3})    prim {}-{} ({:>3})", k.a, k.b, k.weight, p.a, p.b, p.weight);
    }
}
