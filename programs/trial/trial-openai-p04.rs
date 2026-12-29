use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Graph = Vec<Vec<(usize, u32)>>;

struct Routes {
    distance: Vec<u64>,
    previous: Vec<Option<usize>>,
}

fn shortest(graph: &Graph, start: usize) -> Routes {
    let mut distance = vec![u64::MAX; graph.len()];
    let mut previous = vec![None; graph.len()];
    let mut queue = BinaryHeap::from([Reverse((0, start))]);
    distance[start] = 0;

    while let Some(Reverse((cost, node))) = queue.pop() {
        if cost != distance[node] {
            continue;
        }
        for &(neighbor, weight) in &graph[node] {
            let candidate = cost + u64::from(weight);
            if candidate < distance[neighbor] {
                distance[neighbor] = candidate;
                previous[neighbor] = Some(node);
                queue.push(Reverse((candidate, neighbor)));
            }
        }
    }
    Routes { distance, previous }
}

impl Routes {
    fn path(&self, mut node: usize) -> Option<Vec<usize>> {
        if self.distance[node] == u64::MAX {
            return None;
        }
        let mut path = vec![node];
        while let Some(parent) = self.previous[node] {
            path.push(parent);
            node = parent;
        }
        path.reverse();
        Some(path)
    }
}

fn main() {
    let stops = ["Pier", "Park", "Mill", "Inn", "Lake", "Tower", "Island"];
    let mut graph = vec![Vec::new(); stops.len()];
    for (a, b, minutes) in [
        (0, 1, 8),
        (0, 2, 3),
        (2, 1, 2),
        (1, 3, 4),
        (2, 3, 9),
        (3, 4, 1),
        (1, 4, 7),
        (4, 5, 3),
        (0, 5, 20),
    ] {
        graph[a].push((b, minutes));
        graph[b].push((a, minutes));
    }

    let routes = shortest(&graph, 0);
    println!("Walking times from {}", stops[0]);
    for target in 1..stops.len() {
        if let Some(path) = routes.path(target) {
            let names: Vec<_> = path.iter().map(|&i| stops[i]).collect();
            println!("{:>2} min  {}", routes.distance[target], names.join(" → "));
        } else {
            println!("{} is unreachable", stops[target]);
        }
    }
}
