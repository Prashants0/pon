use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
    components: usize,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self { parent: (0..n).collect(), rank: vec![0; n], components: n }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb { return false; }
        if self.rank[ra] < self.rank[rb] {
            self.parent[ra] = rb;
        } else {
            self.parent[rb] = ra;
            if self.rank[ra] == self.rank[rb] { self.rank[ra] += 1; }
        }
        self.components -= 1;
        true
    }
}

type Edge = (usize, usize, u32);

fn normalize_edge(u: usize, v: usize, w: u32) -> Edge {
    if u < v { (u, v, w) } else { (v, u, w) }
}

fn kruskal(n: usize, edges: &[Edge]) -> (u32, Vec<Edge>, usize) {
    let mut sorted = edges.to_vec();
    sorted.sort_by_key(|&(u, v, w)| (w, u.min(v), u.max(v)));
    let mut uf = UnionFind::new(n);
    let mut mst = Vec::with_capacity(n - 1);
    let mut total = 0;
    for (u, v, w) in sorted {
        if uf.union(u, v) {
            mst.push(normalize_edge(u, v, w));
            total += w;
            if mst.len() == n - 1 { break; }
        }
    }
    mst.sort();
    (total, mst, uf.components)
}

fn prim(n: usize, edges: &[Edge], start: usize) -> (u32, Vec<Edge>) {
    let mut adj = vec![Vec::new(); n];
    for &(u, v, w) in edges {
        adj[u].push((v, w));
        adj[v].push((u, w));
    }
    let mut visited = vec![false; n];
    let mut heap: BinaryHeap<Reverse<(u32, usize, usize)>> = BinaryHeap::new();
    visited[start] = true;
    for &(v, w) in &adj[start] {
        heap.push(Reverse((w, start, v)));
    }
    let mut mst = Vec::with_capacity(n - 1);
    let mut total = 0;
    while let Some(Reverse((w, u, v))) = heap.pop() {
        if visited[v] { continue; }
        visited[v] = true;
        mst.push(normalize_edge(u, v, w));
        total += w;
        for &(nxt, nw) in &adj[v] {
            if !visited[nxt] { heap.push(Reverse((nw, v, nxt))); }
        }
    }
    mst.sort();
    (total, mst)
}

fn main() {
    let names = ["A", "B", "C", "D", "E", "F", "G", "H"];
    let edges: Vec<Edge> = vec![
        (0, 1, 4), (0, 2, 8), (1, 2, 11), (1, 3, 8), (2, 4, 7),
        (2, 5, 1), (3, 4, 2), (3, 6, 7),  (3, 7, 4), (4, 5, 6),
        (5, 6, 2), (6, 7, 9), (0, 7, 14), (4, 7, 10),
    ];

    let (kw, k_edges, comps) = kruskal(names.len(), &edges);
    let (pw, p_edges) = prim(names.len(), &edges, 0);

    println!("=== Minimum Spanning Tree Comparison ===");
    println!("Graph: {} vertices, {} edges", names.len(), edges.len());

    let fmt_edges = |es: &[Edge]| -> String {
        es.iter()
            .map(|&(u, v, w)| format!("{}-{}({})", names[u], names[v], w))
            .collect::<Vec<_>>()
            .join(", ")
    };

    println!("\nKruskal (Union-Find, final components = {comps}):");
    println!("  Total weight: {kw}");
    println!("  Edges ({})   : {}", k_edges.len(), fmt_edges(&k_edges));

    println!("\nPrim (min-heap from {}):", names[0]);
    println!("  Total weight: {pw}");
    println!("  Edges ({})   : {}", p_edges.len(), fmt_edges(&p_edges));

    println!("\nComparison:");
    println!("  Weights match     : {}", kw == pw);
    println!("  Edge sets equal   : {}", k_edges == p_edges);
    println!("  Spanning tree ok  : {}", k_edges.len() == names.len() - 1 && p_edges.len() == names.len() - 1);
}
