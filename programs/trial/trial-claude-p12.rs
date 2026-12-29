//! A scheduler for tasks with priorities, durations and dependencies.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};
use std::fmt;

#[derive(Debug, Clone)]
struct Task {
    name: &'static str,
    priority: u8,
    duration: u32,
    needs: Vec<&'static str>,
}

fn task(name: &'static str, priority: u8, duration: u32, needs: &[&'static str]) -> Task {
    Task { name, priority, duration, needs: needs.to_vec() }
}

#[derive(Debug, PartialEq, Eq)]
enum ScheduleError {
    UnknownDependency { task: &'static str, needs: &'static str },
    Cycle(Vec<&'static str>),
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDependency { task, needs } => {
                write!(f, "'{task}' needs '{needs}', which does not exist")
            }
            Self::Cycle(names) => write!(f, "cycle: {}", names.join(" needs ")),
        }
    }
}

struct Slot<'a> {
    task: &'a Task,
    start: u32,
    end: u32,
}

/// Orders the tasks for a single worker: among the tasks that are ready, the
/// highest priority goes first, then the shortest, then the first by name.
fn schedule(tasks: &[Task]) -> Result<Vec<Slot<'_>>, ScheduleError> {
    let index: HashMap<&str, usize> = tasks.iter().enumerate().map(|(i, t)| (t.name, i)).collect();
    let mut dependents = vec![Vec::new(); tasks.len()];
    let mut waiting_for = vec![0; tasks.len()];
    for (i, task) in tasks.iter().enumerate() {
        for &needs in &task.needs {
            let &dependency = index
                .get(needs)
                .ok_or(ScheduleError::UnknownDependency { task: task.name, needs })?;
            dependents[dependency].push(i);
            waiting_for[i] += 1;
        }
    }

    let rank = |i: usize| (tasks[i].priority, Reverse(tasks[i].duration), Reverse(tasks[i].name), i);
    let mut ready: BinaryHeap<_> =
        (0..tasks.len()).filter(|&i| waiting_for[i] == 0).map(rank).collect();
    let mut plan = Vec::with_capacity(tasks.len());
    let mut clock = 0;

    while let Some((.., i)) = ready.pop() {
        let task = &tasks[i];
        plan.push(Slot { task, start: clock, end: clock + task.duration });
        clock += task.duration;
        for &next in &dependents[i] {
            waiting_for[next] -= 1;
            if waiting_for[next] == 0 {
                ready.push(rank(next));
            }
        }
    }

    if plan.len() == tasks.len() {
        Ok(plan)
    } else {
        Err(ScheduleError::Cycle(find_cycle(tasks, &index, &waiting_for)))
    }
}

/// Every task still waiting needs another waiting task, so following those
/// links must come back to a task that was already visited.
fn find_cycle(
    tasks: &[Task],
    index: &HashMap<&str, usize>,
    waiting_for: &[usize],
) -> Vec<&'static str> {
    let mut path: Vec<usize> = Vec::new();
    let mut current = waiting_for.iter().position(|&n| n > 0).expect("a task is still waiting");
    loop {
        if let Some(start) = path.iter().position(|&i| i == current) {
            path.push(current);
            return path[start..].iter().map(|&i| tasks[i].name).collect();
        }
        path.push(current);
        current = tasks[current]
            .needs
            .iter()
            .map(|name| index[name])
            .find(|&i| waiting_for[i] > 0)
            .expect("a waiting task needs another waiting task");
    }
}

fn report(title: &str, tasks: &[Task]) {
    println!("{title}");
    let plan = match schedule(tasks) {
        Ok(plan) => plan,
        Err(error) => {
            println!("  no schedule, {error}");
            return;
        }
    };
    let mut time_by_priority: BTreeMap<u8, u32> = BTreeMap::new();
    for Slot { task, start, end } in &plan {
        let bar = " ".repeat(*start as usize) + &"=".repeat(task.duration as usize);
        println!("  {start:>2}-{end:<2} p{} {:<10} |{bar}", task.priority, task.name);
        *time_by_priority.entry(task.priority).or_default() += task.duration;
    }
    println!("  finished after {}", plan.last().map_or(0, |slot| slot.end));
    for (priority, time) in time_by_priority.iter().rev() {
        println!("  priority {priority}: {time} units");
    }
}

fn main() {
    let mut tasks = vec![
        task("deploy", 9, 2, &["test", "package"]),
        task("package", 5, 3, &["compile"]),
        task("test", 7, 6, &["compile", "fixtures"]),
        task("compile", 5, 5, &["fetch"]),
        task("fetch", 3, 2, &[]),
        task("fixtures", 3, 1, &[]),
        task("docs", 1, 4, &["fetch"]),
        task("lint", 5, 1, &["fetch"]),
    ];
    report("Build plan", &tasks);

    tasks.push(task("announce", 2, 1, &["deploy", "party"]));
    report("\nWith an unknown dependency", &tasks);

    tasks.pop();
    tasks[4].needs.push("package");
    report("\nWith a cycle", &tasks);

    report("\nNothing to do", &[]);
}
