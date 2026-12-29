//! Shortest paths in a weighted graph with Dijkstra's algorithm.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

type Node = usize;

#[derive(Default)]
struct Graph {
    names: Vec<String>,
    index: HashMap<String, Node>,
    edges: Vec<Vec<(Node, u32)>>,
}

impl Graph {
    fn from_roads(roads: &[(&str, &str, u32)]) -> Self {
        let mut graph = Self::default();
        for &(from, to, distance) in roads {
            let a = graph.node(from);
            let b = graph.node(to);
            graph.edges[a].push((b, distance));
            graph.edges[b].push((a, distance));
        }
        graph
    }

    /// The number of a place; a new place is added.
    fn node(&mut self, name: &str) -> Node {
        if let Some(&node) = self.index.get(name) {
            return node;
        }
        let node = self.names.len();
        self.names.push(name.to_string());
        self.index.insert(name.to_string(), node);
        self.edges.push(Vec::new());
        node
    }

    fn find(&self, name: &str) -> Option<Node> {
        self.index.get(name).copied()
    }

    fn shortest_from(&self, start: Node) -> ShortestPaths {
        let mut distance = vec![None; self.names.len()];
        let mut previous = vec![None; self.names.len()];
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        distance[start] = Some(0);

        while let Some(Reverse((so_far, node))) = queue.pop() {
            if distance[node].is_some_and(|best| so_far > best) {
                continue; // an outdated entry
            }
            for &(next, length) in &self.edges[node] {
                let candidate = so_far + length;
                if distance[next].is_none_or(|best| candidate < best) {
                    distance[next] = Some(candidate);
                    previous[next] = Some(node);
                    queue.push(Reverse((candidate, next)));
                }
            }
        }
        ShortestPaths { distance, previous }
    }
}

struct ShortestPaths {
    distance: Vec<Option<u32>>,
    previous: Vec<Option<Node>>,
}

impl ShortestPaths {
    fn path_to(&self, target: Node) -> Option<(u32, Vec<Node>)> {
        let distance = self.distance[target]?;
        let mut path: Vec<Node> =
            std::iter::successors(Some(target), |&node| self.previous[node]).collect();
        path.reverse();
        Some((distance, path))
    }
}

fn main() {
    let graph = Graph::from_roads(&[
        ("Aston", "Birch", 7),
        ("Aston", "Corby", 9),
        ("Aston", "Fenton", 14),
        ("Birch", "Corby", 10),
        ("Birch", "Dover", 15),
        ("Corby", "Dover", 11),
        ("Corby", "Fenton", 2),
        ("Dover", "Elton", 6),
        ("Fenton", "Elton", 9),
        ("Elton", "Glenn", 4),
        ("Dover", "Glenn", 12),
        ("Harbour", "Island", 5),
    ]);

    let start_name = "Aston";
    let start = graph.find(start_name).expect("the start is in the graph");
    let paths = graph.shortest_from(start);

    println!("{} places, starting at {start_name}", graph.names.len());
    for target_name in ["Aston", "Birch", "Dover", "Elton", "Glenn", "Island", "Nowhere"] {
        let Some(target) = graph.find(target_name) else {
            println!("{target_name:<8} is not on the map");
            continue;
        };
        match paths.path_to(target) {
            Some((distance, path)) => {
                let route: Vec<&str> = path.iter().map(|&n| graph.names[n].as_str()).collect();
                println!("{target_name:<8} {distance:>3} km  {}", route.join(" -> "));
            }
            None => println!("{target_name:<8} cannot be reached"),
        }
    }

    let farthest = (0..graph.names.len())
        .filter_map(|node| paths.distance[node].map(|d| (d, node)))
        .max();
    if let Some((distance, node)) = farthest {
        println!("Farthest reachable place: {} ({distance} km)", graph.names[node]);
    }
}
