use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct Components {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl Components {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            size: vec![1; n],
        }
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) -> bool {
        let (mut x, mut y) = (self.root(a), self.root(b));
        if x == y {
            return false;
        }
        if self.size[x] < self.size[y] {
            std::mem::swap(&mut x, &mut y);
        }
        self.parent[y] = x;
        self.size[x] += self.size[y];
        true
    }
}

type Edge = (usize, usize, u32);

fn kruskal(n: usize, edges: &[Edge]) -> Vec<Edge> {
    let mut sorted = edges.to_vec();
    sorted.sort_by_key(|&(_, _, cost)| cost);
    let mut sets = Components::new(n);
    sorted
        .into_iter()
        .filter(|&(a, b, _)| sets.join(a, b))
        .collect()
}

fn prim(n: usize, edges: &[Edge]) -> Vec<Edge> {
    let mut neighbors = vec![Vec::new(); n];
    for &(a, b, cost) in edges {
        neighbors[a].push((b, cost));
        neighbors[b].push((a, cost));
    }
    let mut visited = vec![false; n];
    let mut heap = BinaryHeap::new();
    let mut tree = Vec::new();
    heap.push(Reverse((0, 0, 0)));
    while let Some(Reverse((cost, from, to))) = heap.pop() {
        if visited[to] {
            continue;
        }
        visited[to] = true;
        if from != to {
            tree.push((from, to, cost));
        }
        for &(next, weight) in &neighbors[to] {
            if !visited[next] {
                heap.push(Reverse((weight, to, next)));
            }
        }
    }
    tree
}

fn report(name: &str, n: usize, tree: &[Edge]) -> u32 {
    assert_eq!(tree.len(), n - 1);
    let mut components = Components::new(n);
    let mut total = 0;
    println!("{name}");
    for &(a, b, weight) in tree {
        assert!(components.join(a, b));
        println!("  {a} -- {b}  cost {weight}");
        total += weight;
    }
    println!("Total {total}");
    total
}

fn main() {
    let edges = [
        (0, 1, 7),
        (0, 3, 5),
        (1, 2, 8),
        (1, 3, 9),
        (1, 4, 7),
        (2, 4, 5),
        (3, 4, 15),
        (3, 5, 6),
        (4, 5, 8),
        (4, 6, 9),
        (5, 6, 11),
    ];
    let n = 7;
    let a = report("Kruskal", n, &kruskal(n, &edges));
    let b = report("Prim", n, &prim(n, &edges));
    assert_eq!(a, b);
    println!("Both trees cost {a}.");
}
