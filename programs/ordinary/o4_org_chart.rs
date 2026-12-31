// A company's tree of people from lines of text: shared nodes with links up and down, reports over the tree.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::{Rc, Weak};

struct Person {
    name: String,
    title: String,
    salary: u32,
    boss: RefCell<Weak<Person>>,
    reports: RefCell<Vec<Rc<Person>>>,
    visits: Cell<u32>,
}

#[derive(Debug)]
enum ChartError {
    BadLine { line: usize, why: &'static str },
    BadSalary { line: usize, source: std::num::ParseIntError },
    UnknownBoss { line: usize, boss: String },
    Twice(String),
    Roots(Vec<String>),
    Loop(String),
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChartError::BadLine { line, why } => write!(f, "line {line}: {why}"),
            ChartError::BadSalary { line, source } => write!(f, "line {line}: salary: {source}"),
            ChartError::UnknownBoss { line, boss } => write!(f, "line {line}: nobody is called {boss}"),
            ChartError::Twice(name) => write!(f, "{name} is there twice"),
            ChartError::Roots(names) if names.is_empty() => f.write_str("nobody is at the top"),
            ChartError::Roots(names) => write!(f, "{} people at the top: {}", names.len(), names.join(", ")),
            ChartError::Loop(name) => write!(f, "{name} is their own boss in the end"),
        }
    }
}

struct Chart {
    top: Rc<Person>,
    by_name: BTreeMap<String, Rc<Person>>,
}

impl Chart {
    /// Lines of `name; title; salary; boss`, in any order; the top has no boss.
    fn parse(text: &str) -> Result<Chart, ChartError> {
        let mut by_name: BTreeMap<String, Rc<Person>> = BTreeMap::new();
        let mut bosses: Vec<(usize, Rc<Person>, &str)> = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = raw.split(';').map(str::trim).collect();
            let &[name, title, salary, boss] = fields.as_slice() else {
                return Err(ChartError::BadLine { line, why: "four fields are wanted" });
            };
            if name.is_empty() {
                return Err(ChartError::BadLine { line, why: "the name is empty" });
            }
            let salary = salary.replace('_', "").parse().map_err(|source| ChartError::BadSalary { line, source })?;
            let person = Rc::new(Person { name: name.to_string(), title: title.to_string(), salary, boss: RefCell::default(), reports: RefCell::default(), visits: Cell::new(0) });
            if by_name.insert(name.to_string(), Rc::clone(&person)).is_some() {
                return Err(ChartError::Twice(name.to_string()));
            }
            bosses.push((line, person, boss));
        }
        let mut tops = Vec::new();
        for (line, person, boss) in bosses {
            if boss.is_empty() {
                tops.push(person);
                continue;
            }
            let boss = by_name.get(boss).ok_or_else(|| ChartError::UnknownBoss { line, boss: boss.to_string() })?;
            *person.boss.borrow_mut() = Rc::downgrade(boss);
            boss.reports.borrow_mut().push(person);
        }
        let [top] = tops.as_slice() else {
            return Err(ChartError::Roots(tops.iter().map(|p| p.name.clone()).collect()));
        };
        let chart = Chart { top: Rc::clone(top), by_name };
        // Whoever cannot be reached from the top sits in a loop.
        let reached = chart.top.count();
        if reached != chart.by_name.len() {
            let lost = chart.by_name.values().find(|p| p.chain().is_none()).map_or_else(String::new, |p| p.name.clone());
            chart.unlink();
            return Err(ChartError::Loop(lost));
        }
        Ok(chart)
    }
    fn get(&self, name: &str) -> Option<&Person> {
        self.by_name.get(name).map(Rc::as_ref)
    }
    /// Loops of bosses would never be freed; cut them.
    fn unlink(&self) {
        for person in self.by_name.values() {
            person.reports.borrow_mut().clear();
        }
    }
}

impl Person {
    fn count(&self) -> usize {
        1 + self.reports.borrow().iter().map(|r| r.count()).sum::<usize>()
    }
    fn cost(&self) -> u64 {
        self.visits.set(self.visits.get() + 1);
        self.salary as u64 + self.reports.borrow().iter().map(|r| r.cost()).sum::<u64>()
    }
    fn depth(&self) -> usize {
        1 + self.reports.borrow().iter().map(|r| r.depth()).max().unwrap_or(0)
    }
    /// The bosses from the nearest to the top; `None` when the way up never ends.
    fn chain(&self) -> Option<Vec<Rc<Person>>> {
        let mut chain = Vec::new();
        let mut next = self.boss.borrow().upgrade();
        while let Some(boss) = next {
            if chain.len() > 1000 {
                return None;
            }
            next = boss.boss.borrow().upgrade();
            chain.push(boss);
        }
        Some(chain)
    }
    fn walk<'a>(&'a self, depth: usize, visit: &mut dyn FnMut(&'a Person, usize)) {
        visit(self, depth);
        // The borrow of the list ends with this statement; the people in it live as long as `self`.
        let reports: Vec<*const Person> = self.reports.borrow().iter().map(Rc::as_ptr).collect();
        for report in reports {
            // SAFETY: a person is kept alive by its boss's list, which nobody changes during the walk.
            unsafe { &*report }.walk(depth + 1, visit);
        }
    }
    fn draw(&self, prefix: &str, last: bool, top: bool, out: &mut String) {
        let (branch, next) = match (top, last) {
            (true, _) => ("", String::new()),
            (false, true) => ("└─ ", format!("{prefix}   ")),
            (false, false) => ("├─ ", format!("{prefix}│  ")),
        };
        out.push_str(&format!("{prefix}{branch}{} ({})\n", self.name, self.title));
        let reports = self.reports.borrow();
        for (i, report) in reports.iter().enumerate() {
            report.draw(&next, i + 1 == reports.len(), false, out);
        }
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        if self.title == "Intern" {
            println!("(the intern {} leaves)", self.name);
        }
    }
}

fn common_boss(a: &Person, b: &Person) -> Option<Rc<Person>> {
    let (up_a, up_b) = (a.chain()?, b.chain()?);
    up_a.iter().find(|x| up_b.iter().any(|y| Rc::ptr_eq(x, y))).cloned()
}

const COMPANY: &str = "
# name; title; salary; boss
Ada; CEO; 250_000;
Brook; CTO; 190_000; Ada
Cy; CFO; 180_000; Ada
Dee; Engineering Manager; 150_000; Brook
Eli; Engineer; 120_000; Dee
Fay; Engineer; 125_000; Dee
Gus; Intern; 30_000; Fay
Hui; Designer; 110_000; Brook
Ida; Accountant; 90_000; Cy
Jo; Intern; 28_000; Ida
";

fn main() {
    let chart = Chart::parse(COMPANY).expect("the company is right");
    let mut drawing = String::new();
    chart.top.draw("", true, true, &mut drawing);
    print!("{drawing}");
    println!("{} people, {} levels, {} a year", chart.top.count(), chart.top.depth(), chart.top.cost());
    for name in ["Brook", "Dee", "Gus", "Cy"] {
        let p = chart.get(name).unwrap();
        let chain: Vec<String> = p.chain().unwrap().iter().map(|b| b.name.clone()).collect();
        println!("{name}: {} under them, costs {}, bosses {chain:?}", p.count() - 1, p.cost());
    }
    println!("visits: {:?}", chart.by_name.values().map(|p| (p.name.as_str(), p.visits.get())).collect::<Vec<_>>());
    for (a, b) in [("Gus", "Hui"), ("Gus", "Jo"), ("Eli", "Fay"), ("Gus", "Fay"), ("Ada", "Jo")] {
        let boss = common_boss(chart.get(a).unwrap(), chart.get(b).unwrap());
        println!("{a} and {b} both answer to {:?}", boss.map(|p| p.name.clone()));
    }
    let mut by_level: Vec<(usize, u32, Vec<&str>)> = Vec::new();
    chart.top.walk(0, &mut |p, depth| {
        if by_level.len() <= depth {
            by_level.push((depth, 0, Vec::new()));
        }
        by_level[depth].1 += p.salary;
        by_level[depth].2.push(&p.name);
    });
    for (level, sum, names) in &by_level {
        println!("level {level}: mean {:>9.2} {names:?}", *sum as f64 / names.len() as f64);
    }
    let mut managers: Vec<(&str, usize, f64)> = chart.by_name.values().filter(|p| !p.reports.borrow().is_empty()).map(|p| {
        let reports = p.reports.borrow();
        (p.name.as_str(), reports.len(), reports.iter().map(|r| r.salary as f64).sum::<f64>() / p.salary as f64)
    }).collect();
    managers.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(b.0)));
    for (name, n, ratio) in managers {
        println!("{name:<6} {n} direct, their pay is {ratio:.3} of the manager's");
    }
    println!("strong {} weak {}", Rc::strong_count(&chart.top), Rc::weak_count(&chart.top));
    let fay = Rc::clone(&chart.by_name["Fay"]);
    drop(chart);
    println!("Fay is kept: {} report, boss gone: {}", fay.reports.borrow().len(), fay.boss.borrow().upgrade().is_none());
    drop(fay);

    for (what, text) in [
        ("fields", "Ada; CEO; 1"),
        ("name", "; CEO; 1;"),
        ("salary", "Ada; CEO; lots;"),
        ("negative", "Ada; CEO; -5;"),
        ("boss", "Ada; CEO; 1;\nBo; Dev; 1; Zed"),
        ("twice", "Ada; CEO; 1;\nAda; Dev; 1; Ada"),
        ("two tops", "Ada; CEO; 1;\nBo; CEO; 1;\nCy; Intern; 1; Bo"),
        ("no top", "Ada; CEO; 1; Bo\nBo; CEO; 1; Ada"),
        ("loop", "Ada; CEO; 1;\nBo; Dev; 1; Cy\nCy; Intern; 1; Bo"),
        ("empty", "# nobody\n\n"),
    ] {
        match Chart::parse(text) {
            Ok(c) => println!("{what}: fine with {} people", c.top.count()),
            Err(e) => println!("{what}: {e}"),
        }
    }
}
