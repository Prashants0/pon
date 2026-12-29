struct Tarjan<'a> {
    adj: &'a [Vec<usize>],
    index: usize,
    indices: Vec<Option<usize>>,
    lowlink: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    sccs: Vec<Vec<usize>>,
}

impl<'a> Tarjan<'a> {
    fn run(adj: &'a [Vec<usize>]) -> Vec<Vec<usize>> {
        let n = adj.len();
        let mut t = Self {
            adj,
            index: 0,
            indices: vec![None; n],
            lowlink: vec![0; n],
            on_stack: vec![false; n],
            stack: Vec::new(),
            sccs: Vec::new(),
        };
        for v in 0..n {
            if t.indices[v].is_none() {
                t.strongconnect(v);
            }
        }
        t.sccs
    }

    fn strongconnect(&mut self, v: usize) {
        self.indices[v] = Some(self.index);
        self.lowlink[v] = self.index;
        self.index += 1;
        self.stack.push(v);
        self.on_stack[v] = true;

        for &w in &self.adj[v] {
            if self.indices[w].is_none() {
                self.strongconnect(w);
                self.lowlink[v] = self.lowlink[v].min(self.lowlink[w]);
            } else if self.on_stack[w] {
                self.lowlink[v] = self.lowlink[v].min(self.indices[w].unwrap());
            }
        }

        if self.lowlink[v] == self.indices[v].unwrap() {
            let mut comp = Vec::new();
            loop {
                let w = self.stack.pop().unwrap();
                self.on_stack[w] = false;
                comp.push(w);
                if w == v {
                    break;
                }
            }
            comp.sort();
            self.sccs.push(comp);
        }
    }
}

fn main() {
    let n = 10;
    let mut adj = vec![Vec::new(); n];
    let edges = [
        (0, 1), (1, 2), (2, 0),
        (2, 3), (3, 4), (4, 5), (5, 3),
        (5, 6), (6, 7), (7, 6),
        (7, 8), (8, 9),
    ];
    for (u, v) in edges {
        adj[u].push(v);
    }

    let mut sccs = Tarjan::run(&adj);
    sccs.sort();
    println!("scc count = {}", sccs.len());
    for (i, c) in sccs.iter().enumerate() {
        println!("  comp {i}: {c:?}");
    }

    let mut comp_of = vec![0usize; n];
    for (ci, comp) in sccs.iter().enumerate() {
        for &v in comp {
            comp_of[v] = ci;
        }
    }
    let mut dag_edges = Vec::new();
    for (u, v) in edges {
        if comp_of[u] != comp_of[v] {
            dag_edges.push((comp_of[u], comp_of[v]));
        }
    }
    dag_edges.sort();
    dag_edges.dedup();
    println!("condensation edges: {dag_edges:?}");
}
