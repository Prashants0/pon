use std::collections::BTreeSet;

struct Task {
    name: &'static str,
    priority: u8,
    duration: u32,
    needs: &'static [usize],
}

fn cycle(tasks: &[Task], pending: &BTreeSet<usize>) -> Vec<&'static str> {
    // Every remaining task has at least one unfinished prerequisite.
    let mut node = *pending.first().unwrap();
    let mut path = Vec::new();
    loop {
        if let Some(start) = path.iter().position(|&i| i == node) {
            path.push(node);
            return path[start..].iter().map(|&i: &usize| tasks[i].name).collect();
        }
        path.push(node);
        node = *tasks[node].needs.iter().find(|id| pending.contains(id)).unwrap();
    }
}

fn schedule(tasks: &[Task]) {
    let mut pending: BTreeSet<_> = (0..tasks.len()).collect();
    let mut time = 0;
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .copied()
            .filter(|&id| tasks[id].needs.iter().all(|dep| !pending.contains(dep)))
            .max_by_key(|&id| (tasks[id].priority, std::cmp::Reverse(id)));

        let Some(id) = ready else {
            let chain = cycle(tasks, &pending);
            println!("Cycle (each requires the next): {}", chain.join(" → "));
            return;
        };
        let task = &tasks[id];
        let end = time + task.duration;
        println!("{time:02}–{end:02}  {} (priority {})", task.name, task.priority);
        time = end;
        pending.remove(&id);
    }
    println!("Finished in {time} minutes");
}

fn main() {
    let mut tasks = [
        Task {
            name: "Measure",
            priority: 3,
            duration: 4,
            needs: &[],
        },
        Task {
            name: "Cut",
            priority: 6,
            duration: 8,
            needs: &[0],
        },
        Task {
            name: "Mix paint",
            priority: 2,
            duration: 3,
            needs: &[],
        },
        Task {
            name: "Paint",
            priority: 5,
            duration: 9,
            needs: &[1, 2],
        },
        Task {
            name: "Inspect",
            priority: 8,
            duration: 2,
            needs: &[3],
        },
        Task {
            name: "Pack",
            priority: 4,
            duration: 5,
            needs: &[4],
        },
    ];
    println!("Workshop schedule");
    schedule(&tasks);

    println!("\nWith an extra dependency");
    tasks[2].needs = &[4];
    schedule(&tasks);
}
