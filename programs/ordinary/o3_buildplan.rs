//! A `make`-like planner: reads rules, finds what is out of date from timestamps,
//! orders the work, reports cycles, and schedules the jobs on several workers.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

#[derive(Debug, Clone)]
struct Rule {
    target: String,
    deps: Vec<String>,
    commands: Vec<String>,
    cost: u32,
    line: usize,
}

#[derive(Debug)]
enum PlanError {
    Syntax { line: usize, message: String },
    DuplicateRule { target: String, first: usize, second: usize },
    NoRule { target: String, needed_by: Option<String> },
    Cycle(Vec<String>),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::Syntax { line, message } => write!(f, "line {line}: {message}"),
            PlanError::DuplicateRule { target, first, second } => write!(f, "line {second}: `{target}` already has a rule at line {first}"),
            PlanError::NoRule { target, needed_by: Some(parent) } => write!(f, "no rule to make `{target}`, needed by `{parent}`"),
            PlanError::NoRule { target, needed_by: None } => write!(f, "no rule to make `{target}`"),
            PlanError::Cycle(path) => write!(f, "dependency cycle: {}", path.join(" -> ")),
        }
    }
}

#[derive(Debug, Default)]
struct Project {
    rules: BTreeMap<String, Rule>,
    variables: HashMap<String, String>,
    /// Modification times of files that exist.
    files: HashMap<String, u64>,
    default_target: Option<String>,
}

impl Project {
    fn expand(&self, text: &str, line: usize) -> Result<String, PlanError> {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("$(") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let end = after.find(')').ok_or_else(|| PlanError::Syntax { line, message: "`$(` without `)`".to_string() })?;
            let name = &after[..end];
            let value = self.variables.get(name).ok_or_else(|| PlanError::Syntax { line, message: format!("unknown variable `{name}`") })?;
            out.push_str(value);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn parse(text: &str) -> Result<Project, PlanError> {
        let mut project = Project::default();
        let mut current: Option<String> = None;
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let without_comment = raw.split('#').next().unwrap_or("");
            if without_comment.trim().is_empty() {
                continue;
            }
            if let Some(command) = without_comment.strip_prefix('\t').or_else(|| without_comment.strip_prefix("    ")) {
                let target = current.as_ref().ok_or(PlanError::Syntax { line, message: "command before any rule".into() })?;
                let command = project.expand(command.trim(), line)?;
                let rule = project.rules.get_mut(target).unwrap();
                if let Some(cost) = command.strip_prefix("@cost ") {
                    rule.cost = cost.trim().parse().map_err(|e| PlanError::Syntax { line, message: format!("bad cost: {e}") })?;
                } else {
                    rule.commands.push(command);
                }
            } else if let Some((name, value)) = without_comment.split_once('=').filter(|(name, _)| !name.contains(':')) {
                let value = project.expand(value.trim(), line)?;
                project.variables.insert(name.trim().to_string(), value);
                current = None;
            } else if let Some((targets, deps)) = without_comment.split_once(':') {
                let deps: Vec<String> = project.expand(deps, line)?.split_whitespace().map(String::from).collect();
                let target = project.expand(targets.trim(), line)?;
                if target.is_empty() || target.contains(char::is_whitespace) {
                    return Err(PlanError::Syntax { line, message: "a rule needs exactly one target".to_string() });
                }
                if let Some(first) = project.rules.get(&target) {
                    return Err(PlanError::DuplicateRule { target, first: first.line, second: line });
                }
                project.default_target.get_or_insert_with(|| target.clone());
                project.rules.insert(target.clone(), Rule { target: target.clone(), deps, commands: vec![], cost: 1, line });
                current = Some(target);
            } else {
                return Err(PlanError::Syntax { line, message: format!("cannot read `{}`", without_comment.trim()) });
            }
        }
        Ok(project)
    }

    /// Targets in an order in which every dependency comes first (depth-first, with cycle detection).
    fn order(&self, goal: &str) -> Result<Vec<&Rule>, PlanError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            InProgress,
            Done,
        }
        fn visit<'p>(project: &'p Project, name: &str, parent: Option<&str>, marks: &mut HashMap<String, Mark>, path: &mut Vec<String>, out: &mut Vec<&'p Rule>) -> Result<(), PlanError> {
            match marks.get(name) {
                Some(Mark::Done) => return Ok(()),
                Some(Mark::InProgress) => {
                    let start = path.iter().position(|p| p == name).unwrap_or(0);
                    let mut cycle = path[start..].to_vec();
                    cycle.push(name.to_string());
                    return Err(PlanError::Cycle(cycle));
                }
                None => {}
            }
            let Some(rule) = project.rules.get(name) else {
                // A plain source file is fine if it exists.
                return if project.files.contains_key(name) {
                    Ok(())
                } else {
                    Err(PlanError::NoRule { target: name.to_string(), needed_by: parent.map(str::to_string) })
                };
            };
            marks.insert(name.to_string(), Mark::InProgress);
            path.push(name.to_string());
            for dep in &rule.deps {
                visit(project, dep, Some(name), marks, path, out)?;
            }
            path.pop();
            marks.insert(name.to_string(), Mark::Done);
            out.push(rule);
            Ok(())
        }
        let mut out = Vec::new();
        visit(self, goal, None, &mut HashMap::new(), &mut Vec::new(), &mut out)?;
        Ok(out)
    }

    /// The rules that must run, with the reason.
    fn outdated(&self, goal: &str) -> Result<Vec<(&Rule, String)>, PlanError> {
        let mut rebuilt: HashSet<&str> = HashSet::new();
        let mut work = Vec::new();
        for rule in self.order(goal)? {
            let own_time = self.files.get(&rule.target);
            let reason = if let Some(dep) = rule.deps.iter().find(|d| rebuilt.contains(d.as_str())) {
                Some(format!("`{dep}` is rebuilt"))
            } else if let Some(&time) = own_time {
                rule.deps
                    .iter()
                    .filter_map(|d| self.files.get(d).map(|&t| (t, d)))
                    .filter(|&(t, _)| t > time)
                    .max()
                    .map(|(_, dep)| format!("`{dep}` is newer"))
            } else if rule.commands.is_empty() {
                None
            } else {
                Some("it does not exist".to_string())
            };
            if let Some(reason) = reason {
                rebuilt.insert(&rule.target);
                work.push((rule, reason));
            }
        }
        Ok(work)
    }
}

/// Runs the jobs on `workers` workers; a job may start when all its dependencies in the plan are done.
fn schedule(work: &[(&Rule, String)], workers: usize) -> (u32, Vec<Vec<(u32, String)>>) {
    let in_plan: BTreeSet<&str> = work.iter().map(|(r, _)| r.target.as_str()).collect();
    let mut waiting_for: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unlocks: HashMap<&str, Vec<&str>> = HashMap::new();
    for (rule, _) in work {
        let deps: Vec<&str> = rule.deps.iter().map(String::as_str).filter(|d| in_plan.contains(d)).collect();
        waiting_for.insert(&rule.target, deps.len());
        for dep in deps {
            unlocks.entry(dep).or_default().push(&rule.target);
        }
    }
    let cost: HashMap<&str, u32> = work.iter().map(|(r, _)| (r.target.as_str(), r.cost)).collect();
    let mut ready: VecDeque<&str> = work.iter().map(|(r, _)| r.target.as_str()).filter(|t| waiting_for[t] == 0).collect();
    let mut running: Vec<Option<(u32, &str)>> = vec![None; workers];
    let mut timeline = vec![Vec::new(); workers];
    let mut now = 0;
    let mut finished = 0;
    while finished < work.len() {
        for (worker, slot) in running.iter_mut().enumerate() {
            if slot.is_none() {
                if let Some(job) = ready.pop_front() {
                    *slot = Some((now + cost[job], job));
                    timeline[worker].push((now, job.to_string()));
                }
            }
        }
        // Jump to the moment the next job ends.
        now = running.iter().flatten().map(|&(end, _)| end).min().expect("something is running while work is left");
        for slot in running.iter_mut() {
            if let Some((end, job)) = *slot {
                if end == now {
                    *slot = None;
                    finished += 1;
                    for &next in unlocks.get(job).map(Vec::as_slice).unwrap_or_default() {
                        let left = waiting_for.get_mut(next).unwrap();
                        *left -= 1;
                        if *left == 0 {
                            ready.push_back(next);
                        }
                    }
                }
            }
        }
    }
    (now, timeline)
}

const MAKEFILE: &str = "
# a small C project
CC = cc -O2
OBJ = main.o parse.o eval.o util.o
OUT = build/app

all: $(OUT) docs

$(OUT): $(OBJ) libmath.a
\t@cost 4
\t$(CC) -o $(OUT) $(OBJ) libmath.a

main.o: main.c parse.h eval.h
\t@cost 3
\t$(CC) -c main.c
parse.o: parse.c parse.h util.h
\t@cost 5
\t$(CC) -c parse.c
eval.o: eval.c eval.h parse.h util.h
\t@cost 6
\t$(CC) -c eval.c
util.o: util.c util.h
\t@cost 2
\t$(CC) -c util.c
libmath.a: math.c
\t@cost 7
\t$(CC) -c math.c
\tar rcs libmath.a math.o
docs: manual.html
manual.html: manual.md
    @cost 2
    markdown manual.md > manual.html
clean:
\trm -f $(OBJ) $(OUT)
";

fn report(project: &Project, goal: &str) {
    match project.outdated(goal) {
        Err(e) => println!("  {goal}: error: {e}"),
        Ok(work) if work.is_empty() => println!("  {goal}: nothing to do"),
        Ok(work) => {
            for (rule, reason) in &work {
                println!("  {:<12} because {reason}{}", rule.target, rule.commands.first().map(|c| format!("  [{c}]")).unwrap_or_default());
            }
            let serial: u32 = work.iter().map(|(r, _)| r.cost).sum();
            for workers in [1, 2, 4] {
                let (time, timeline) = schedule(&work, workers);
                let lanes: Vec<String> = timeline.iter().map(|lane| lane.iter().map(|(start, job)| format!("{start}:{job}")).collect::<Vec<_>>().join(" ")).collect();
                println!("  {workers} worker(s): done at {time} (serial {serial})  {}", lanes.join(" | "));
            }
        }
    }
}

fn main() {
    let mut project = Project::parse(MAKEFILE).unwrap_or_else(|e| panic!("{e}"));
    println!("{} rules, default target {:?}, CC = {:?}", project.rules.len(), project.default_target.as_deref().unwrap(), project.variables["CC"]);
    for (i, source) in ["main.c", "parse.c", "eval.c", "util.c", "math.c", "parse.h", "eval.h", "util.h", "manual.md"].iter().enumerate() {
        project.files.insert(source.to_string(), 100 + i as u64);
    }
    println!("fresh checkout:");
    report(&project, "all");
    // Pretend everything was built at time 200.
    let built: Vec<String> = project.rules.values().filter(|r| !r.commands.is_empty() && r.target != "clean").map(|r| r.target.clone()).collect();
    for target in built {
        project.files.insert(target, 200);
    }
    println!("after a full build:");
    report(&project, "all");
    println!("after editing util.h:");
    project.files.insert("util.h".into(), 300);
    report(&project, "all");
    println!("after editing only the manual:");
    project.files.insert("util.h".into(), 100);
    project.files.insert("manual.md".into(), 301);
    report(&project, "all");
    report(&project, "build/app");
    report(&project, "clean");
    report(&project, "install");
    project.files.remove("eval.h");
    report(&project, "all");
    let order: Vec<&str> = project.order("build/app").map(|rules| rules.iter().map(|r| r.target.as_str()).collect()).unwrap_or_default();
    println!("order: {order:?}");

    let broken = [
        "a: b\nb: c\nc: a\n",
        "self: self\n",
        "\techo too early\n",
        "x: y\nx: z\n",
        "x: $(UNDEFINED)\n",
        "x: $(OPEN\n",
        "just some words\n",
        "two targets: dep\n",
        "x:\n\t@cost many\n",
    ];
    for text in broken {
        let result = Project::parse(text).and_then(|p| {
            let goal = p.default_target.clone().unwrap_or_default();
            p.order(&goal).map(|rules| rules.len())
        });
        match result {
            Ok(n) => println!("{text:?}: {n} rules in order"),
            Err(e) => println!("{text:?}: {e}"),
        }
    }
}
