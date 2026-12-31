//! Maximum flow with Dinic's algorithm, used for a pipe network and for assigning people to tasks.
use std::collections::VecDeque;

#[derive(Debug, Clone)]
struct Arc {
    to: usize,
    capacity: i64,
    flow: i64,
}

#[derive(Debug, Default)]
struct FlowNetwork {
    arcs: Vec<Arc>,
    /// For each node the indices of its arcs; arc `i ^ 1` is the reverse of arc `i`.
    outgoing: Vec<Vec<usize>>,
}

impl FlowNetwork {
    fn with_nodes(n: usize) -> Self {
        FlowNetwork { arcs: Vec::new(), outgoing: vec![Vec::new(); n] }
    }

    fn add_edge(&mut self, from: usize, to: usize, capacity: i64) -> usize {
        let id = self.arcs.len();
        self.arcs.push(Arc { to, capacity, flow: 0 });
        self.arcs.push(Arc { to: from, capacity: 0, flow: 0 });
        self.outgoing[from].push(id);
        self.outgoing[to].push(id + 1);
        id
    }

    fn residual(&self, arc: usize) -> i64 {
        self.arcs[arc].capacity - self.arcs[arc].flow
    }

    fn levels(&self, source: usize, sink: usize) -> Option<Vec<u32>> {
        let mut level = vec![u32::MAX; self.outgoing.len()];
        level[source] = 0;
        let mut queue = VecDeque::from([source]);
        while let Some(node) = queue.pop_front() {
            for &arc in &self.outgoing[node] {
                let to = self.arcs[arc].to;
                if self.residual(arc) > 0 && level[to] == u32::MAX {
                    level[to] = level[node] + 1;
                    queue.push_back(to);
                }
            }
        }
        (level[sink] != u32::MAX).then_some(level)
    }

    fn push(&mut self, node: usize, sink: usize, limit: i64, level: &[u32], next: &mut [usize]) -> i64 {
        if node == sink {
            return limit;
        }
        while next[node] < self.outgoing[node].len() {
            let arc = self.outgoing[node][next[node]];
            let to = self.arcs[arc].to;
            if self.residual(arc) > 0 && level[to] == level[node] + 1 {
                let pushed = self.push(to, sink, limit.min(self.residual(arc)), level, next);
                if pushed > 0 {
                    self.arcs[arc].flow += pushed;
                    self.arcs[arc ^ 1].flow -= pushed;
                    return pushed;
                }
            }
            next[node] += 1;
        }
        0
    }

    fn max_flow(&mut self, source: usize, sink: usize) -> (i64, u32) {
        let mut total = 0;
        let mut phases = 0;
        while let Some(level) = self.levels(source, sink) {
            phases += 1;
            let mut next = vec![0; self.outgoing.len()];
            loop {
                let pushed = self.push(source, sink, i64::MAX, &level, &mut next);
                if pushed == 0 {
                    break;
                }
                total += pushed;
            }
        }
        (total, phases)
    }

    /// Nodes still reachable from the source in the residual graph: one side of a minimum cut.
    fn source_side(&self, source: usize) -> Vec<bool> {
        let mut seen = vec![false; self.outgoing.len()];
        let mut stack = vec![source];
        seen[source] = true;
        while let Some(node) = stack.pop() {
            for &arc in &self.outgoing[node] {
                let to = self.arcs[arc].to;
                if self.residual(arc) > 0 && !seen[to] {
                    seen[to] = true;
                    stack.push(to);
                }
            }
        }
        seen
    }
}

fn pipes() {
    let names = ["source", "a", "b", "c", "d", "e", "sink"];
    let id = |name: &str| names.iter().position(|n| *n == name).unwrap();
    let pipes = [
        ("source", "a", 16),
        ("source", "b", 13),
        ("a", "b", 10),
        ("b", "a", 4),
        ("a", "c", 12),
        ("c", "b", 9),
        ("b", "d", 14),
        ("d", "c", 7),
        ("c", "sink", 20),
        ("d", "sink", 4),
        ("d", "e", 5),
        ("e", "sink", 3),
    ];
    let mut net = FlowNetwork::with_nodes(names.len());
    let ids: Vec<usize> = pipes.iter().map(|&(from, to, cap)| net.add_edge(id(from), id(to), cap)).collect();
    let (flow, phases) = net.max_flow(id("source"), id("sink"));
    println!("pipes: max flow {flow} in {phases} phases");
    for (&(from, to, cap), &arc) in pipes.iter().zip(&ids) {
        let used = net.arcs[arc].flow;
        let mark = match used {
            0 => "unused",
            u if u == cap => "full",
            _ => "",
        };
        println!("  {from:>6} -> {to:<5} {used:>2}/{cap:<2} {mark}");
    }
    let side = net.source_side(id("source"));
    let cut: Vec<String> = pipes
        .iter()
        .filter(|(from, to, _)| side[id(from)] && !side[id(to)])
        .map(|(from, to, cap)| format!("{from}->{to}:{cap}"))
        .collect();
    let cut_total: i64 = pipes.iter().filter(|(from, to, _)| side[id(from)] && !side[id(to)]).map(|p| p.2).sum();
    println!("  minimum cut {cut:?} = {cut_total}");
    assert_eq!(flow, cut_total);
    // What goes in comes out, at every inner node.
    for node in 1..names.len() - 1 {
        let balance: i64 = net.outgoing[node].iter().map(|&arc| net.arcs[arc].flow).sum();
        assert_eq!(balance, 0, "node {} leaks", names[node]);
    }
}

fn assignment() {
    let people: [(&str, &[&str]); 5] = [
        ("Ann", &["design", "review"]),
        ("Ben", &["design"]),
        ("Cho", &["review", "testing", "deploy"]),
        ("Dev", &["testing"]),
        ("Eli", &["testing", "design"]),
    ];
    let tasks = ["design", "review", "testing", "deploy", "docs"];
    // node numbers: 0 source, 1..=people, then tasks, then the sink
    let task_node = |t: &str| 1 + people.len() + tasks.iter().position(|x| *x == t).unwrap();
    let sink = 1 + people.len() + tasks.len();
    let mut net = FlowNetwork::with_nodes(sink + 1);
    let mut choices = Vec::new();
    for (i, (person, skills)) in people.iter().enumerate() {
        net.add_edge(0, i + 1, 1);
        for skill in skills.iter() {
            choices.push((*person, *skill, net.add_edge(i + 1, task_node(skill), 1)));
        }
    }
    for task in tasks {
        net.add_edge(task_node(task), sink, 1);
    }
    let (matched, _) = net.max_flow(0, sink);
    println!("assignment: {matched} of {} tasks get a person", tasks.len());
    let mut taken: Vec<(&str, &str)> = choices.iter().filter(|c| net.arcs[c.2].flow == 1).map(|&(p, t, _)| (t, p)).collect();
    taken.sort();
    for (task, person) in &taken {
        println!("  {task:<8} {person}");
    }
    let open: Vec<&str> = tasks.iter().copied().filter(|t| taken.iter().all(|(task, _)| task != t)).collect();
    let idle: Vec<&str> = people.iter().map(|p| p.0).filter(|p| !taken.iter().any(|(_, person)| person == p)).collect();
    println!("  open tasks {open:?}, idle people {idle:?}");
}

fn layered(width: usize, layers: usize) {
    // A wide layered network with pseudo-random capacities.
    let node = |layer: usize, i: usize| 1 + layer * width + i;
    let sink = 1 + width * layers;
    let mut net = FlowNetwork::with_nodes(sink + 1);
    let mut seed = 12345u32;
    let mut capacity = || {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        (seed >> 16) as i64 % 20 + 1
    };
    for i in 0..width {
        net.add_edge(0, node(0, i), 50);
        net.add_edge(node(layers - 1, i), sink, 50);
    }
    for layer in 0..layers - 1 {
        for i in 0..width {
            for j in [i, (i + 1) % width, (i + 3) % width] {
                net.add_edge(node(layer, i), node(layer + 1, j), capacity());
            }
        }
    }
    let (flow, phases) = net.max_flow(0, sink);
    let saturated = net.arcs.iter().step_by(2).filter(|a| a.flow == a.capacity).count();
    println!("layered {width}x{layers}: flow {flow}, {phases} phases, {saturated} of {} pipes full", net.arcs.len() / 2);
}

fn main() {
    pipes();
    assignment();
    layered(8, 6);
    layered(30, 12);
    let mut empty = FlowNetwork::with_nodes(2);
    println!("no pipes: {:?}", empty.max_flow(0, 1));
}
