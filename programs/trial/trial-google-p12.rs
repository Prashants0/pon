use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

struct Task {
    name: &'static str,
    priority: u32,
    duration: u32,
    deps: &'static [&'static str],
}

struct Scheduled {
    name: &'static str,
    priority: u32,
    start: u32,
    end: u32,
}

fn find_cycle(tasks: &[Task], index: &HashMap<&'static str, usize>) -> Vec<&'static str> {
    let mut color = vec![0u8; tasks.len()]; // 0=unvisited, 1=visiting, 2=done
    let mut stack = Vec::new();

    fn dfs(
        u: usize,
        tasks: &[Task],
        index: &HashMap<&'static str, usize>,
        color: &mut [u8],
        stack: &mut Vec<usize>,
    ) -> Option<Vec<&'static str>> {
        color[u] = 1;
        stack.push(u);
        for &dep in tasks[u].deps {
            let v = index[dep];
            if color[v] == 1 {
                let start = stack.iter().position(|&x| x == v).unwrap();
                let mut cycle: Vec<_> = stack[start..].iter().map(|&i| tasks[i].name).collect();
                cycle.push(tasks[v].name);
                return Some(cycle);
            }
            if color[v] == 0 {
                if let Some(cycle) = dfs(v, tasks, index, color, stack) {
                    return Some(cycle);
                }
            }
        }
        stack.pop();
        color[u] = 2;
        None
    }

    for i in 0..tasks.len() {
        if color[i] == 0 {
            if let Some(cycle) = dfs(i, tasks, index, &mut color, &mut stack) {
                return cycle;
            }
        }
    }
    Vec::new()
}

fn schedule(tasks: &[Task]) -> Result<Vec<Scheduled>, Vec<&'static str>> {
    let index: HashMap<&'static str, usize> = tasks.iter().enumerate().map(|(i, t)| (t.name, i)).collect();
    let n = tasks.len();
    let mut indegree = vec![0usize; n];
    let mut dependents = vec![Vec::new(); n];

    for (i, task) in tasks.iter().enumerate() {
        indegree[i] = task.deps.len();
        for &dep in task.deps {
            dependents[index[dep]].push(i);
        }
    }

    let mut ready = BinaryHeap::new();
    for (i, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            ready.push((tasks[i].priority, Reverse(tasks[i].name), i));
        }
    }

    let mut order = Vec::with_capacity(n);
    let mut clock = 0;
    while let Some((_, _, u)) = ready.pop() {
        let start = clock;
        clock += tasks[u].duration;
        order.push(Scheduled { name: tasks[u].name, priority: tasks[u].priority, start, end: clock });
        for &next in &dependents[u] {
            indegree[next] -= 1;
            if indegree[next] == 0 {
                ready.push((tasks[next].priority, Reverse(tasks[next].name), next));
            }
        }
    }

    if order.len() == n { Ok(order) } else { Err(find_cycle(tasks, &index)) }
}

fn main() {
    let release_plan = [
        Task { name: "fetch_deps", priority: 5, duration: 2, deps: &[] },
        Task { name: "lint", priority: 3, duration: 1, deps: &["fetch_deps"] },
        Task { name: "compile", priority: 9, duration: 4, deps: &["fetch_deps"] },
        Task { name: "unit_tests", priority: 8, duration: 3, deps: &["compile"] },
        Task { name: "docs", priority: 2, duration: 2, deps: &["compile"] },
        Task { name: "package", priority: 7, duration: 2, deps: &["lint", "unit_tests"] },
        Task { name: "publish", priority: 10, duration: 1, deps: &["package", "docs"] },
    ];

    println!("Release Pipeline Schedule (highest priority ready task first):");
    match schedule(&release_plan) {
        Ok(plan) => {
            for (step, item) in plan.iter().enumerate() {
                println!(
                    "  {}. {:<12} | prio {:>2} | t={:>2}..{:>2} ({}m)",
                    step + 1, item.name, item.priority, item.start, item.end, item.end - item.start,
                );
            }
            println!("Total duration: {}m", plan.last().map_or(0, |s| s.end));
        }
        Err(cycle) => println!("  Error: cycle detected: {}", cycle.join(" -> ")),
    }

    let broken_plan = [
        Task { name: "init", priority: 5, duration: 1, deps: &[] },
        Task { name: "build", priority: 8, duration: 3, deps: &["init", "deploy"] },
        Task { name: "verify", priority: 7, duration: 2, deps: &["build"] },
        Task { name: "deploy", priority: 9, duration: 2, deps: &["verify"] },
    ];

    println!("\nBroken Pipeline Check:");
    match schedule(&broken_plan) {
        Ok(_) => println!("  Scheduled without errors."),
        Err(cycle) => println!("  Cycle detected (dependency chain): {}", cycle.join(" -> ")),
    }
}
