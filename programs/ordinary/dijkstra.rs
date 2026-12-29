#[derive(Clone, Debug)]
struct Edge {
    to: usize,
    cost: i64,
}
#[derive(Clone)]
struct Graph {
    edges: Vec<Vec<Edge>>,
}
impl Graph {
    fn new(size: usize) -> Self {
        Self {
            edges: vec![vec![]; size],
        }
    }
    fn len(&self) -> usize {
        self.edges.len()
    }
    fn add(&mut self, a: usize, b: usize, cost: i64) {
        assert!(a < self.len() && b < self.len());
        self.edges[a].push(Edge {
            to: b,
            cost,
        });
    }
    fn reversed(&self) -> Self {
        let mut g = Self::new(self.len());
        for (a, list) in self.edges.iter().enumerate() {
            for e in list {
                g.add(e.to, a, e.cost);
            }
        }
        g
    }
    fn grid(width: usize, height: usize) -> Self {
        let mut g = Self::new(width * height);
        for y in 0..height {
            for x in 0..width {
                let v = y * width + x;
                if x + 1 < width {
                    g.add(v, v + 1, (v % 11 + 1) as i64);
                }
                if y + 1 < height {
                    g.add(v, v + width, (v % 7 + 2) as i64);
                }
                if y + 1 < height && x + 1 < width && v % 5 == 0 {
                    g.add(v, v + width + 1, 4);
                }
            }
        }
        g
    }
    fn solve(&self, start: usize) -> Vec<i64> {
        let n = self.len();

        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let mut heap = BinaryHeap::new();
        let mut dist = vec![i64::MAX; n];
        dist[start] = 0;
        heap.push(Reverse((0, start)));
        while let Some(Reverse((d, v))) = heap.pop() {
            if d != dist[v] {
                continue;
            }
            for e in &self.edges[v] {
                let candidate = d + e.cost;
                if candidate < dist[e.to] {
                    dist[e.to] = candidate;
                    heap.push(Reverse((candidate, e.to)));
                }
            }
        }
        dist.into_iter()
            .map(|x| {
                if x == i64::MAX {
                    -1
                } else {
                    x
                }
            })
            .collect()
    }
}
fn report(values: &[i64]) {
    let mut total = 0;
    let mut available = 0;
    let mut largest = 0;
    for &v in values {
        if v >= 0 {
            available += 1;
            total += v;
            largest = largest.max(v);
        }
    }
    println!(
        "reachable {available}/{} total {total} max {largest}",
        values.len()
    );
    for i in 0..values.len().min(5) {
        println!("node {i} = {}", values[i]);
    }
}
fn main() {
    let g = Graph::grid(180, 150);
    let back = g.reversed();
    for source in [0, 3, 120, g.len() / 2] {
        println!("outbound from {source}");
        report(&g.solve(source));
        println!("inbound to {source}");
        report(&back.solve(source));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn singleton() {
        let g = Graph::new(1);
        assert_eq!(g.solve(0).len(), 1);
    }
    #[test]
    fn reverse_preserves_cost() {
        let mut g = Graph::new(3);
        g.add(0, 1, 7);
        g.add(1, 2, 5);
        let r = g.reversed();
        assert_eq!(r.edges[1][0].to, 0);
        assert_eq!(r.edges[2][0].cost, 5);
    }
    #[test]
    fn disconnected() {
        let mut g = Graph::new(4);
        g.add(0, 1, 2);
        g.add(2, 3, 1);
        let v = g.solve(0);
        assert_eq!(v[3], -1);
    }
    #[test]
    fn small_grid() {
        let g = Graph::grid(3, 3);
        let v = g.solve(0);
        assert_eq!(v.len(), 9);
        assert!(v.iter().all(|x| *x >= 0));
    }

    #[test]
    fn blank_graph() {
        let graph = Graph::new(0);
        assert_eq!(graph.len(), 0);
        assert_eq!(graph.reversed().len(), 0);
    }

    #[test]
    fn narrow_grid() {
        let graph = Graph::grid(1, 5);
        let forward = graph.solve(0);
        let backward = graph.reversed().solve(4);
        for i in 0..5 {
            assert!(forward[i] >= 0);
            assert!(backward[i] >= 0);
        }
        assert_eq!(graph.solve(4)[0], -1);
    }
}
