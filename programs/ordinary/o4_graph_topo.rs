// A generic directed graph with borrowed iterators: topological order, cycles, longest path.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{self, Debug, Display};

#[derive(Debug, Clone)]
struct Graph<N, E> {
    nodes: Vec<N>,
    edges: Vec<Vec<(usize, E)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct NodeId(usize);

#[derive(Debug, PartialEq)]
enum GraphError<N> {
    Cycle(Vec<N>),
    Unknown(String),
}

impl<N: Display> Display for GraphError<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphError::Cycle(path) => {
                f.write_str("cycle: ")?;
                for (i, n) in path.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" -> ")?;
                    }
                    write!(f, "{n}")?;
                }
                Ok(())
            }
            GraphError::Unknown(name) => write!(f, "`{name}` is not a node"),
        }
    }
}

struct Neighbors<'g, N, E> {
    graph: &'g Graph<N, E>,
    inner: std::slice::Iter<'g, (usize, E)>,
}

impl<'g, N, E> Iterator for Neighbors<'g, N, E> {
    type Item = (NodeId, &'g N, &'g E);
    fn next(&mut self) -> Option<Self::Item> {
        let (to, weight) = self.inner.next()?;
        Some((NodeId(*to), &self.graph.nodes[*to], weight))
    }
}

impl<N, E> Default for Graph<N, E> {
    fn default() -> Self {
        Graph { nodes: Vec::new(), edges: Vec::new() }
    }
}

impl<N: PartialEq + Clone, E> Graph<N, E> {
    fn node(&mut self, value: N) -> NodeId {
        if let Some(i) = self.nodes.iter().position(|n| *n == value) {
            return NodeId(i);
        }
        self.nodes.push(value);
        self.edges.push(Vec::new());
        NodeId(self.nodes.len() - 1)
    }
    fn edge(&mut self, from: N, to: N, weight: E) {
        let (a, b) = (self.node(from), self.node(to));
        self.edges[a.0].push((b.0, weight));
    }
    fn find<Q: ?Sized>(&self, value: &Q) -> Option<NodeId>
    where
        N: PartialEq<Q>,
    {
        self.nodes.iter().position(|n| n == value).map(NodeId)
    }
    fn neighbors(&self, id: NodeId) -> Neighbors<'_, N, E> {
        Neighbors { graph: self, inner: self.edges[id.0].iter() }
    }
    fn ids(&self) -> impl Iterator<Item = NodeId> + use<N, E> {
        (0..self.nodes.len()).map(NodeId)
    }
    fn in_degrees(&self) -> Vec<usize> {
        let mut degrees = vec![0; self.nodes.len()];
        for id in self.ids() {
            for (to, _, _) in self.neighbors(id) {
                degrees[to.0] += 1;
            }
        }
        degrees
    }
    /// Kahn's algorithm; what is ready first comes first, in the order of insertion.
    fn topological(&self) -> Result<Vec<NodeId>, GraphError<N>> {
        let mut degrees = self.in_degrees();
        let mut ready: VecDeque<NodeId> = self.ids().filter(|id| degrees[id.0] == 0).collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = ready.pop_front() {
            order.push(id);
            for (to, _, _) in self.neighbors(id) {
                degrees[to.0] -= 1;
                if degrees[to.0] == 0 {
                    ready.push_back(to);
                }
            }
        }
        if order.len() == self.nodes.len() {
            return Ok(order);
        }
        let start = self.ids().find(|id| degrees[id.0] > 0).expect("something is left");
        Err(GraphError::Cycle(self.cycle_from(start, &degrees)))
    }
    fn cycle_from(&self, start: NodeId, left: &[usize]) -> Vec<N> {
        let mut path = vec![start];
        loop {
            let last = *path.last().unwrap();
            let next = self.neighbors(last).map(|(to, _, _)| to).find(|to| left[to.0] > 0).unwrap_or(start);
            if let Some(at) = path.iter().position(|p| *p == next) {
                let mut cycle: Vec<N> = path[at..].iter().map(|id| self.nodes[id.0].clone()).collect();
                cycle.push(self.nodes[next.0].clone());
                return cycle;
            }
            path.push(next);
        }
    }
    fn reachable(&self, from: NodeId) -> BTreeSet<NodeId> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(id) = stack.pop() {
            if seen.insert(id) {
                stack.extend(self.neighbors(id).map(|(to, _, _)| to));
            }
        }
        seen
    }
}

impl<N: PartialEq + Clone> Graph<N, u32> {
    /// The longest way through the graph: how long each node waits, and the critical path.
    fn critical_path(&self) -> Result<(u32, Vec<&N>), GraphError<N>> {
        let order = self.topological()?;
        let mut best: Vec<(u32, Option<NodeId>)> = vec![(0, None); self.nodes.len()];
        for &id in &order {
            for (to, _, &cost) in self.neighbors(id) {
                let candidate = best[id.0].0 + cost;
                if candidate > best[to.0].0 {
                    best[to.0] = (candidate, Some(id));
                }
            }
        }
        let (mut at, total) = order.iter().map(|id| (*id, best[id.0].0)).max_by_key(|&(id, t)| (t, std::cmp::Reverse(id))).unwrap_or((NodeId(0), 0));
        let mut path = vec![&self.nodes[at.0]];
        while let Some(prev) = best[at.0].1 {
            path.push(&self.nodes[prev.0]);
            at = prev;
        }
        path.reverse();
        Ok((total, path))
    }
}

fn parse(text: &str) -> Graph<String, u32> {
    let mut g = Graph::default();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(from), Some("->"), Some(to), cost) => {
                let cost = cost.and_then(|c| c.parse().ok()).unwrap_or(1);
                g.edge(from.to_string(), to.to_string(), cost);
            }
            (Some(single), None, ..) => {
                g.node(single.to_string());
            }
            _ => println!("skipped: {line}"),
        }
    }
    g
}

fn show<N: Display, E>(g: &Graph<N, E>, ids: &[NodeId]) -> String {
    ids.iter().map(|id| g.nodes[id.0].to_string()).collect::<Vec<_>>().join(" ")
}

const BUILD: &str = "
    fetch -> unpack 2
    unpack -> configure 1
    configure -> compile 3
    compile -> link 12
    compile -> docs 4
    configure -> generate 5
    generate -> compile 2
    link -> test 9
    link -> package 2
    docs -> package 1
    test -> package 1
    lint
    this is wrong
";

fn main() {
    let g = parse(BUILD);
    println!("{} nodes, {} edges", g.nodes.len(), g.edges.iter().map(Vec::len).sum::<usize>());
    match g.topological() {
        Ok(order) => println!("order: {}", show(&g, &order)),
        Err(e) => println!("{e}"),
    }
    let (total, path) = g.critical_path().unwrap();
    println!("critical path takes {total}: {}", path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" > "));
    let compile = g.find("compile").unwrap();
    for (id, name, cost) in g.neighbors(compile) {
        println!("  compile -> {name} (node {}, cost {cost})", id.0);
    }
    let after: Vec<NodeId> = g.reachable(compile).into_iter().collect();
    println!("after compile: {}", show(&g, &after));
    let mut by_degree: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for (id, d) in g.ids().zip(g.in_degrees()) {
        by_degree.entry(d).or_default().push(&g.nodes[id.0]);
    }
    println!("by number of inputs: {by_degree:?}");
    println!("{:?}", g.find("nothing").map(|id| id.0).ok_or(GraphError::<String>::Unknown("nothing".into())).map_err(|e| e.to_string()));

    let mut cyclic = g.clone();
    cyclic.edge("package".to_string(), "configure".to_string(), 1);
    match cyclic.critical_path() {
        Ok((t, _)) => println!("took {t}"),
        Err(e) => println!("{e}"),
    }
    let mut numbers: Graph<u8, ()> = Graph::default();
    for (a, b) in [(1, 2), (2, 3), (3, 1), (3, 4), (0, 1)] {
        numbers.edge(a, b, ());
    }
    println!("{:?}", numbers.topological().map_err(|e| e.to_string()));
    println!("{:?}", numbers.reachable(numbers.find(&3).unwrap()).iter().map(|id| numbers.nodes[id.0]).collect::<Vec<_>>());
}
