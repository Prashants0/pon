use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::fmt::{Debug, Display};
use std::hash::Hash;

#[derive(Debug, Clone)]
struct Graph<N> { ids: HashMap<N, usize>, names: Vec<N>, edges: Vec<Vec<(usize, u32)>> }
impl<N: Eq + Hash + Clone + Ord + Debug> Graph<N> {
    fn new() -> Self { Graph { ids: HashMap::new(), names: Vec::new(), edges: Vec::new() } }
    fn id(&mut self, n: N) -> usize {
        if let Some(&i) = self.ids.get(&n) { return i }
        let i = self.names.len();
        self.ids.insert(n.clone(), i);
        self.names.push(n);
        self.edges.push(vec![]);
        i
    }
    fn edge(&mut self, a: N, b: N, w: u32) -> &mut Self { let (a, b) = (self.id(a), self.id(b)); self.edges[a].push((b, w)); self }
    fn both(&mut self, a: N, b: N, w: u32) -> &mut Self { self.edge(a.clone(), b.clone(), w).edge(b, a, w) }
    fn shortest(&self, from: &N) -> Vec<Option<(u32, usize)>> {
        let mut best = vec![None; self.names.len()];
        let Some(&start) = self.ids.get(from) else { return best };
        let mut heap = BinaryHeap::from([(Reverse(0), start, start)]);
        while let Some((Reverse(d), at, by)) = heap.pop() {
            if best[at].is_some() { continue }
            best[at] = Some((d, by));
            heap.extend(self.edges[at].iter().filter(|(to, _)| best[*to].is_none()).map(|&(to, w)| (Reverse(d + w), to, at)));
        }
        best
    }
    fn path(&self, from: &N, to: &N) -> Option<(u32, Vec<&N>)> {
        let best = self.shortest(from);
        let mut at = *self.ids.get(to)?;
        let total = best[at]?.0;
        let mut path = vec![&self.names[at]];
        while let Some((_, by)) = best[at].filter(|b| b.1 != at) { at = by; path.push(&self.names[at]); }
        path.reverse();
        Some((total, path))
    }
    fn topological(&self) -> Result<Vec<N>, BTreeSet<N>> {
        let mut need = vec![0; self.names.len()];
        self.edges.iter().flatten().for_each(|e| need[e.0] += 1);
        let mut ready: BTreeSet<(&N, usize)> = need.iter().enumerate().filter(|(_, n)| **n == 0).map(|(i, _)| (&self.names[i], i)).collect();
        let mut out = Vec::with_capacity(need.len());
        while let Some((n, i)) = ready.pop_first() {
            out.push(n.clone());
            for &(to, _) in &self.edges[i] { need[to] -= 1; if need[to] == 0 { ready.insert((&self.names[to], to)); } }
        }
        if out.len() == need.len() { Ok(out) } else { Err(need.iter().zip(&self.names).filter_map(|(n, name)| (*n > 0).then(|| name.clone())).collect()) }
    }
    fn components(&self) -> Vec<Vec<&N>> {
        fn go(g: &[Vec<(usize, u32)>], at: usize, state: &mut (usize, Vec<Option<usize>>, Vec<usize>, Vec<usize>, Vec<Vec<usize>>)) {
            state.1[at] = Some(state.0);
            state.2[at] = state.0;
            state.0 += 1;
            state.3.push(at);
            for &(to, _) in &g[at] {
                match state.1[to] { None => { go(g, to, state); state.2[at] = state.2[at].min(state.2[to]) } Some(i) if state.3.contains(&to) => state.2[at] = state.2[at].min(i), _ => {} }
            }
            if Some(state.2[at]) == state.1[at] { let k = state.3.iter().rposition(|&x| x == at).unwrap(); state.4.push(state.3.drain(k..).collect()); }
        }
        let n = self.names.len();
        let mut state = (0, vec![None; n], vec![0; n], vec![], vec![]);
        for i in 0..n { if state.1[i].is_none() { go(&self.edges, i, &mut state) } }
        let mut all: Vec<Vec<&N>> = state.4.iter().map(|c| { let mut c: Vec<&N> = c.iter().map(|&i| &self.names[i]).collect(); c.sort(); c }).collect();
        all.sort();
        all
    }
    fn bfs<'g>(&'g self, from: &N) -> impl Iterator<Item = (usize, &'g N)> + 'g {
        let mut queue: VecDeque<(usize, usize)> = self.ids.get(from).map(|&i| (0, i)).into_iter().collect();
        let mut seen: HashSet<usize> = queue.iter().map(|q| q.1).collect();
        std::iter::from_fn(move || { let (d, at) = queue.pop_front()?; for &(to, _) in &self.edges[at] { if seen.insert(to) { queue.push_back((d + 1, to)) } } Some((d, &self.names[at])) })
    }
}
struct Union { up: Vec<usize>, size: Vec<u32> }
impl Union {
    fn new(n: usize) -> Self { Union { up: Vec::from_iter(0..n), size: vec![1; n] } }
    fn find(&mut self, x: usize) -> usize { if self.up[x] != x { self.up[x] = self.find(self.up[x]) } self.up[x] }
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b { return false }
        if self.size[a] < self.size[b] { std::mem::swap(&mut a, &mut b) }
        self.up[b] = a; self.size[a] += self.size[b];
        true
    }
}
fn list<T: Display>(all: impl IntoIterator<Item = T>) -> String { all.into_iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" → ") }

fn main() {
    let mut roads = Graph::new();
    roads.both("Bern", "Basel", 95).both("Bern", "Zürich", 125).both("Zürich", "Chur", 120).both("Basel", "Zürich", 85).both("Bern", "Genf", 160).both("Zürich", "Bern", 119);
    roads.id("Insel");
    for to in ["Chur", "Bern", "Insel", "Rom"] { match roads.path(&"Genf", &to) { Some((km, path)) => println!("{km:>4} km {}", list(path)), None => println!("no way to {to}") } }
    println!("{}", list(roads.bfs(&"Genf").map(|(d, n)| format!("{d}:{n}"))));
    let mut edges: Vec<(u32, usize, usize)> = roads.edges.iter().enumerate().flat_map(|(a, l)| l.iter().filter(move |e| a < e.0).map(move |&(b, w)| (w, a, b))).collect();
    edges.sort_unstable();
    let mut u = Union::new(roads.names.len());
    let tree: Vec<_> = edges.iter().filter(|e| u.join(e.1, e.2)).collect();
    println!("{} {:?}", tree.iter().map(|e| e.0).sum::<u32>(), tree.iter().map(|&&(w, a, b)| (roads.names[a], roads.names[b], w)).collect::<Vec<_>>());
    println!("{} groups", (0..roads.names.len()).map(|i| u.find(i)).collect::<HashSet<_>>().len());
    let mut tasks: Graph<String> = Graph::new();
    for line in "link: compile\nrun: link\ncompile: parse check\ncheck: parse\ntest: link".lines() { let (t, needs) = line.split_once(": ").unwrap(); for n in needs.split(' ') { tasks.edge(n.to_string(), t.to_string(), 1); } }
    println!("{}", tasks.topological().map_or_else(|c| format!("cycle {c:?}"), list));
    tasks.edge("run".into(), "parse".into(), 1);
    println!("{:?}", tasks.topological());
    println!("{:?}", tasks.components());
    let mut deg = BTreeMap::<usize, Vec<_>>::new(); for (n, e) in tasks.names.iter().zip(&tasks.edges) { deg.entry(e.len()).or_default().push(&n[..]) } println!("{deg:?} {:?}", deg.last_key_value());
    let mut grid = Graph::new(); for x in 0..4i32 { for y in 0..4i32 { for (dx, dy) in [(1, 0), (0, 1)] { if x + dx < 4 && y + dy < 4 { grid.both((x, y), (x + dx, y + dy), ((x * 3 + y * 7) % 5 + 1) as u32); } } } }
    println!("{:?}", grid.path(&(0, 0), &(3, 3)));
}
