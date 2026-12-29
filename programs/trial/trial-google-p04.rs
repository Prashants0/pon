use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct Graph {
    names: Vec<&'static str>,
    edges: Vec<Vec<(usize, u32)>>,
}

impl Graph {
    fn new(names: &[&'static str]) -> Self {
        Self {
            names: names.to_vec(),
            edges: vec![Vec::new(); names.len()],
        }
    }

    fn index_of(&self, name: &str) -> usize {
        self.names
            .iter()
            .position(|&n| n == name)
            .expect("unknown node name")
    }

    fn add_edge(&mut self, from: &str, to: &str, weight: u32) {
        let u = self.index_of(from);
        let v = self.index_of(to);
        self.edges[u].push((v, weight));
    }

    fn dijkstra(&self, source: usize) -> (Vec<Option<u32>>, Vec<Option<usize>>) {
        let n = self.names.len();
        let mut dist = vec![None; n];
        let mut prev = vec![None; n];
        let mut heap = BinaryHeap::new();

        dist[source] = Some(0);
        heap.push(Reverse((0u32, source)));

        while let Some(Reverse((cost, u))) = heap.pop() {
            if dist[u].is_some_and(|best| cost > best) {
                continue;
            }
            for &(v, weight) in &self.edges[u] {
                let next_cost = cost + weight;
                if dist[v].is_none_or(|best| next_cost < best) {
                    dist[v] = Some(next_cost);
                    prev[v] = Some(u);
                    heap.push(Reverse((next_cost, v)));
                }
            }
        }
        (dist, prev)
    }

    fn reconstruct_path(&self, prev: &[Option<usize>], start: usize, target: usize) -> Vec<&'static str> {
        let mut path = Vec::new();
        let mut cur = Some(target);
        while let Some(node) = cur {
            path.push(self.names[node]);
            if node == start {
                break;
            }
            cur = prev[node];
        }
        path.reverse();
        path
    }
}

fn build_network() -> Graph {
    let nodes = ["Hub", "North", "East", "South", "West", "Port", "Summit", "Depot"];
    let mut g = Graph::new(&nodes);

    let links = [
        ("Hub", "North", 4),
        ("Hub", "East", 9),
        ("Hub", "West", 6),
        ("North", "East", 3),
        ("North", "Summit", 11),
        ("East", "South", 2),
        ("East", "Port", 7),
        ("West", "South", 5),
        ("West", "Port", 12),
        ("South", "Port", 3),
        ("South", "Summit", 6),
        ("Port", "Summit", 2),
        ("Depot", "Hub", 8),
    ];

    for (from, to, w) in links {
        g.add_edge(from, to, w);
    }
    g
}

fn main() {
    let graph = build_network();
    let start_name = "Hub";
    let start = graph.index_of(start_name);
    let (dist, prev) = graph.dijkstra(start);

    let targets = ["North", "East", "South", "Port", "Summit", "Depot"];
    println!("Shortest Paths from {start_name} (Dijkstra):");
    println!("{}", "-".repeat(56));

    for target_name in targets {
        let target = graph.index_of(target_name);
        match dist[target] {
            Some(cost) => {
                let path = graph.reconstruct_path(&prev, start, target);
                println!("  -> {:<7} | cost {:>2} | {}", target_name, cost, path.join(" -> "));
            }
            None => {
                println!("  -> {:<7} | unreachable from {}", target_name, start_name);
            }
        }
    }
}
