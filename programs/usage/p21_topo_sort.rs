use std::collections::{BTreeMap, BTreeSet};

fn topo_sort(nodes: &[&str], deps: &[(&str, &str)]) -> Result<Vec<String>, Vec<String>> {
    let mut indeg: BTreeMap<&str, usize> = BTreeMap::new();
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for &n in nodes {
        indeg.insert(n, 0);
        adj.insert(n, Vec::new());
    }
    for &(before, after) in deps {
        adj.entry(before).or_default().push(after);
        *indeg.entry(after).or_insert(0) += 1;
    }

    let mut ready: BTreeSet<&str> = indeg
        .iter()
        .filter(|&(_, &d)| d == 0)
        .map(|(&k, _)| k)
        .collect();

    let mut order = Vec::with_capacity(nodes.len());
    while let Some(&u) = ready.iter().next() {
        ready.remove(u);
        order.push(u.to_string());
        if let Some(nbrs) = adj.get(u) {
            for &v in nbrs {
                let d = indeg.get_mut(v).unwrap();
                *d -= 1;
                if *d == 0 {
                    ready.insert(v);
                }
            }
        }
    }

    if order.len() == nodes.len() {
        Ok(order)
    } else {
        let remaining: Vec<String> = indeg
            .iter()
            .filter(|&(_, &d)| d > 0)
            .map(|(&k, _)| k.to_string())
            .collect();
        Err(remaining)
    }
}

fn main() {
    let targets = ["lex", "parse", "ast", "typeck", "ir", "opt", "codegen", "link", "cli"];
    let deps = [
        ("lex", "parse"),
        ("ast", "parse"),
        ("parse", "typeck"),
        ("ast", "typeck"),
        ("typeck", "ir"),
        ("ir", "opt"),
        ("opt", "codegen"),
        ("codegen", "link"),
        ("link", "cli"),
        ("parse", "cli"),
    ];
    match topo_sort(&targets, &deps) {
        Ok(order) => println!("build order: {}", order.join(" -> ")),
        Err(cyc) => println!("cycle nodes: {cyc:?}"),
    }

    let cyc_nodes = ["a", "b", "c", "d"];
    let cyc_deps = [("a", "b"), ("b", "c"), ("c", "a"), ("c", "d")];
    match topo_sort(&cyc_nodes, &cyc_deps) {
        Ok(order) => println!("order: {order:?}"),
        Err(cyc) => println!("detected cycle subset: {cyc:?}"),
    }
}
