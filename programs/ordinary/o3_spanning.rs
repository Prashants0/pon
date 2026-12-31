//! Union-find, Kruskal and Prim spanning trees, connected components and bridges on a road network.
use std::collections::{BTreeSet, BinaryHeap, HashMap};

struct DisjointSet {
    parent: Vec<usize>,
    size: Vec<usize>,
    sets: usize,
}

impl DisjointSet {
    fn new(n: usize) -> Self {
        DisjointSet { parent: (0..n).collect(), size: vec![1; n], sets: n }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b {
            return false;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
        self.sets -= 1;
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    weight: u32,
    a: usize,
    b: usize,
}

struct Network<'n> {
    names: Vec<&'n str>,
    index: HashMap<&'n str, usize>,
    edges: Vec<Edge>,
}

impl<'n> Network<'n> {
    fn parse(text: &'n str) -> Result<Self, String> {
        let mut net = Network { names: vec![], index: HashMap::new(), edges: vec![] };
        for (number, line) in text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())) {
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts[..] {
                [a, "--", b, weight] => {
                    let weight = weight.parse().map_err(|e| format!("line {number}: {weight:?}: {e}"))?;
                    let (a, b) = (net.node(a), net.node(b));
                    if a == b {
                        return Err(format!("line {number}: road from a town to itself"));
                    }
                    net.edges.push(Edge { weight, a, b });
                }
                [lonely] => {
                    net.node(lonely);
                }
                _ => return Err(format!("line {number}: cannot read {line:?}")),
            }
        }
        Ok(net)
    }

    fn node(&mut self, name: &'n str) -> usize {
        *self.index.entry(name).or_insert_with(|| {
            self.names.push(name);
            self.names.len() - 1
        })
    }

    fn label(&self, e: &Edge) -> String {
        format!("{}-{}({})", self.names[e.a], self.names[e.b], e.weight)
    }

    fn kruskal(&self) -> (Vec<Edge>, usize) {
        let mut sorted = self.edges.clone();
        sorted.sort();
        let mut sets = DisjointSet::new(self.names.len());
        let tree = sorted.into_iter().filter(|e| sets.union(e.a, e.b)).collect();
        (tree, sets.sets)
    }

    fn adjacency(&self) -> Vec<Vec<(usize, u32)>> {
        let mut adjacent = vec![Vec::new(); self.names.len()];
        for e in &self.edges {
            adjacent[e.a].push((e.b, e.weight));
            adjacent[e.b].push((e.a, e.weight));
        }
        adjacent
    }

    fn prim(&self, start: usize) -> u32 {
        let adjacent = self.adjacency();
        let mut in_tree = vec![false; self.names.len()];
        let mut heap = BinaryHeap::from([(std::cmp::Reverse(0u32), start)]);
        let mut total = 0;
        while let Some((std::cmp::Reverse(weight), node)) = heap.pop() {
            if std::mem::replace(&mut in_tree[node], true) {
                continue;
            }
            total += weight;
            heap.extend(adjacent[node].iter().filter(|(next, _)| !in_tree[*next]).map(|&(next, w)| (std::cmp::Reverse(w), next)));
        }
        total
    }

    fn components(&self) -> Vec<Vec<&'n str>> {
        let mut sets = DisjointSet::new(self.names.len());
        for e in &self.edges {
            sets.union(e.a, e.b);
        }
        let mut groups: HashMap<usize, Vec<&str>> = HashMap::new();
        for (i, name) in self.names.iter().enumerate() {
            groups.entry(sets.find(i)).or_default().push(name);
        }
        let mut result: Vec<Vec<&str>> = groups.into_values().collect();
        result.iter_mut().for_each(|g| g.sort_unstable());
        result.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        result
    }

    /// Roads whose loss cuts the network (Tarjan's low-link values).
    fn bridges(&self) -> BTreeSet<(&'n str, &'n str)> {
        struct Search<'a> {
            adjacent: &'a [Vec<(usize, u32)>],
            order: Vec<Option<u32>>,
            low: Vec<u32>,
            clock: u32,
            found: Vec<(usize, usize)>,
        }
        impl Search<'_> {
            fn visit(&mut self, node: usize, parent: Option<usize>) {
                self.clock += 1;
                self.order[node] = Some(self.clock);
                self.low[node] = self.clock;
                let mut skipped_parent = false;
                for &(next, _) in &self.adjacent[node] {
                    if Some(next) == parent && !skipped_parent {
                        skipped_parent = true;
                        continue;
                    }
                    match self.order[next] {
                        Some(seen) => self.low[node] = self.low[node].min(seen),
                        None => {
                            self.visit(next, Some(node));
                            self.low[node] = self.low[node].min(self.low[next]);
                            if self.low[next] > self.order[node].unwrap() {
                                self.found.push((node, next));
                            }
                        }
                    }
                }
            }
        }
        let adjacent = self.adjacency();
        let n = self.names.len();
        let mut search = Search { adjacent: &adjacent, order: vec![None; n], low: vec![0; n], clock: 0, found: vec![] };
        for node in 0..n {
            if search.order[node].is_none() {
                search.visit(node, None);
            }
        }
        search
            .found
            .iter()
            .map(|&(a, b)| {
                let (a, b) = (self.names[a], self.names[b]);
                if a <= b { (a, b) } else { (b, a) }
            })
            .collect()
    }
}

const ROADS: &str = "
// north
Aston -- Brook 7
Aston -- Dale 5
Brook -- Corby 8
Brook -- Dale 9
Brook -- Elm 7
Corby -- Elm 5
Dale -- Elm 15
Dale -- Ford 6
Elm -- Ford 8
Elm -- Glen 9
Ford -- Glen 11
Glen -- Hythe 4
// an island
Iver -- Jarrow 3
Jarrow -- Kew 2
Kew -- Iver 2
Lone
";

fn main() {
    let net = match Network::parse(ROADS) {
        Ok(net) => net,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    println!("{} towns, {} roads, total length {}", net.names.len(), net.edges.len(), net.edges.iter().map(|e| e.weight).sum::<u32>());
    let (tree, parts) = net.kruskal();
    let cost: u32 = tree.iter().map(|e| e.weight).sum();
    println!("spanning forest of {parts} parts, cost {cost}:");
    for chunk in tree.chunks(4) {
        println!("  {}", chunk.iter().map(|e| net.label(e)).collect::<Vec<_>>().join("  "));
    }
    let by_prim: u32 = net.components().iter().map(|group| net.prim(net.index[group[0]])).sum();
    println!("prim agrees: {} ({by_prim})", by_prim == cost);
    for (i, group) in net.components().iter().enumerate() {
        println!("component {}: {}", i + 1, group.join(", "));
    }
    println!("bridges: {:?}", net.bridges());
    let heaviest = tree.iter().max_by_key(|e| e.weight).map(|e| net.label(e));
    let unused: Vec<String> = net.edges.iter().filter(|e| !tree.contains(e)).map(|e| net.label(e)).collect();
    println!("heaviest tree road: {heaviest:?}; unused: {}", unused.join(" "));
    let mut sets = DisjointSet::new(10);
    let merged: Vec<bool> = [(0, 1), (2, 3), (1, 3), (0, 2), (9, 9), (4, 5)].iter().map(|&(a, b)| sets.union(a, b)).collect();
    let root = sets.find(0);
    println!("{merged:?} leave {} sets; size of 0's set: {}", sets.sets, sets.size[root]);
    for bad in ["A -- B x", "A -- A 3", "A B C", "A -- B -1"] {
        println!("{bad:?}: {}", Network::parse(bad).err().unwrap_or_default());
    }
}
