use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct Graph {
    adj: Vec<Vec<(usize, u64)>>,
}

impl Graph {
    fn new(n: usize) -> Self {
        Self { adj: vec![Vec::new(); n] }
    }

    fn add_edge(&mut self, u: usize, v: usize, w: u64) {
        self.adj[u].push((v, w));
    }

    fn dijkstra(&self, src: usize) -> (Vec<u64>, Vec<Option<usize>>) {
        let n = self.adj.len();
        let mut dist = vec![u64::MAX; n];
        let mut prev = vec![None; n];
        let mut heap = BinaryHeap::new();

        dist[src] = 0;
        heap.push(Reverse((0u64, src)));

        while let Some(Reverse((d, u))) = heap.pop() {
            if d > dist[u] {
                continue;
            }
            for &(v, w) in &self.adj[u] {
                let nd = d.saturating_add(w);
                if nd < dist[v] {
                    dist[v] = nd;
                    prev[v] = Some(u);
                    heap.push(Reverse((nd, v)));
                }
            }
        }
        (dist, prev)
    }

    fn reconstruct_path(prev: &[Option<usize>], target: usize) -> Vec<usize> {
        let mut path = Vec::new();
        let mut cur = Some(target);
        while let Some(node) = cur {
            path.push(node);
            cur = prev[node];
        }
        path.reverse();
        path
    }
}

fn main() {
    let mut g = Graph::new(8);
    let edges = [
        (0, 1, 4), (0, 2, 2), (1, 2, 1), (1, 3, 5),
        (2, 3, 8), (2, 4, 10), (3, 4, 2), (3, 5, 6),
        (4, 5, 3), (4, 6, 7), (5, 6, 1), (6, 7, 2),
        (2, 5, 12), (1, 4, 9),
    ];
    for (u, v, w) in edges {
        g.add_edge(u, v, w);
    }

    let (dist, prev) = g.dijkstra(0);
    for target in 0..8 {
        if dist[target] == u64::MAX {
            println!("0 -> {target}: unreachable");
        } else {
            let path = Graph::reconstruct_path(&prev, target);
            println!("0 -> {target}: dist={} path={path:?}", dist[target]);
        }
    }
}
