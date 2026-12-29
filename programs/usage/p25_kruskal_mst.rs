#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Edge {
    u: usize,
    v: usize,
    weight: i64,
}

struct DisjointSet {
    parent: Vec<usize>,
    rank: Vec<u8>,
    components: usize,
}

impl DisjointSet {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
            components: n,
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return false;
        }
        match self.rank[ra].cmp(&self.rank[rb]) {
            std::cmp::Ordering::Less => self.parent[ra] = rb,
            std::cmp::Ordering::Greater => self.parent[rb] = ra,
            std::cmp::Ordering::Equal => {
                self.parent[rb] = ra;
                self.rank[ra] += 1;
            }
        }
        self.components -= 1;
        true
    }
}

fn kruskal(n: usize, mut edges: Vec<Edge>) -> (i64, Vec<Edge>, usize) {
    edges.sort_by_key(|e| (e.weight, e.u, e.v));
    let mut dsu = DisjointSet::new(n);
    let mut chosen = Vec::new();
    let mut total = 0i64;

    for e in edges {
        if dsu.union(e.u, e.v) {
            total += e.weight;
            chosen.push(e);
            if chosen.len() + 1 == n {
                break;
            }
        }
    }
    (total, chosen, dsu.components)
}

fn main() {
    let raw = [
        (0, 1, 7), (0, 3, 5), (1, 2, 8), (1, 3, 9), (1, 4, 7),
        (2, 4, 5), (3, 4, 15), (3, 5, 6), (4, 5, 8), (4, 6, 9),
        (5, 6, 11), (6, 7, 3), (2, 7, 14),
    ];
    let edges: Vec<Edge> = raw
        .into_iter()
        .map(|(u, v, weight)| Edge { u, v, weight })
        .collect();

    let (total, mst, comps) = kruskal(8, edges);
    println!("mst total={total} edges={} components={comps}", mst.len());
    for e in &mst {
        println!("  {} -- {} (w={})", e.u, e.v, e.weight);
    }
}
