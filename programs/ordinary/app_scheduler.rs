//! A priority scheduler with deadlines, dependencies and retries.
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
struct TaskId(u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
enum Priority { Low, #[default] Normal, High, Critical }

type Job = Rc<dyn Fn(u32) -> Result<Duration, String>>;

#[derive(Clone)]
struct Task { id: TaskId, name: &'static str, priority: Priority, deadline: Duration, after: Vec<TaskId>, job: Job, attempts: u32 }

impl fmt::Debug for Task {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Task").field("id", &self.id).field("name", &self.name).field("priority", &self.priority).finish_non_exhaustive()
    }
}
impl PartialEq for Task { fn eq(&self, other: &Self) -> bool { self.id == other.id } }
impl Eq for Task {}
impl PartialOrd for Task { fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
impl Ord for Task {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority.cmp(&other.priority).then_with(|| Reverse(self.deadline).cmp(&Reverse(other.deadline))).then_with(|| other.id.cmp(&self.id))
    }
}

#[derive(Debug)]
enum Event { Started(TaskId, Duration), Finished { id: TaskId, late: bool }, Retried { id: TaskId, why: String }, GaveUp(TaskId) }

#[derive(Default)]
struct Scheduler { ready: BinaryHeap<Task>, waiting: HashMap<TaskId, Task>, done: HashSet<TaskId>, log: VecDeque<Event>, now: Duration, next: u32 }

impl Scheduler {
    const MAX_ATTEMPTS: u32 = 3;
    fn add<F>(&mut self, name: &'static str, priority: Priority, deadline_ms: u64, after: &[TaskId], job: F) -> TaskId
    where F: Fn(u32) -> Result<Duration, String> + 'static {
        let id = TaskId(self.next);
        self.next += 1;
        let task = Task { id, name, priority, deadline: Duration::from_millis(deadline_ms), after: after.to_vec(), job: Rc::new(job), attempts: 0 };
        if task.after.iter().all(|t| self.done.contains(t)) { self.ready.push(task) } else { self.waiting.insert(id, task); }
        id
    }
    fn release(&mut self) {
        let free: BTreeSet<TaskId> = self.waiting.values().filter(|t| t.after.iter().all(|a| self.done.contains(a))).map(|t| t.id).collect();
        self.ready.extend(free.iter().filter_map(|id| self.waiting.remove(id)));
    }
    fn step(&mut self) -> Option<TaskId> {
        let mut task = self.ready.pop()?;
        let id = task.id;
        self.log.push_back(Event::Started(id, self.now));
        task.attempts += 1;
        match (task.job)(task.attempts) {
            Ok(took) => {
                self.now += took;
                self.done.insert(id);
                self.log.push_back(Event::Finished { id, late: self.now > task.deadline });
                self.release();
            }
            Err(_) if task.attempts >= Self::MAX_ATTEMPTS => self.log.push_back(Event::GaveUp(id)),
            Err(why) => {
                self.now += Duration::from_millis(1);
                self.log.push_back(Event::Retried { id, why });
                self.ready.push(task);
            }
        }
        Some(id)
    }
    fn run(&mut self) -> usize { std::iter::from_fn(|| self.step()).count() }
}

fn ms(n: u64) -> Result<Duration, String> { Ok(Duration::from_millis(n)) }

fn main() {
    let mut s = Scheduler::default();
    let fetch = s.add("fetch", Priority::Normal, 50, &[], |n| if n < 3 { Err(format!("timeout #{n}")) } else { ms(20) });
    let parse = s.add("parse", Priority::High, 30, &[fetch], |_| ms(5));
    let _ = s.add("log", Priority::Low, 1000, &[], |_| ms(1));
    let urgent = s.add("alarm", Priority::Critical, 10, &[], |_| ms(3));
    let same = s.add("sooner", Priority::Normal, 40, &[], |_| ms(2));
    s.add("report", Priority::default(), 100, &[parse, urgent, same], |_| ms(30));
    let broken = s.add("broken", Priority::High, 5, &[], |_| Err("no".into()));
    s.add("never", Priority::High, 5, &[broken], |_| ms(1));
    println!("{:?}", s.ready.peek());
    println!("steps: {}", s.run());
    while let Some(e) = s.log.pop_front() {
        match e {
            Event::Started(id, at) => println!("{at:>8?} start {}", id.0),
            Event::Finished { id: TaskId(n), late } => println!("         done  {n}{}", if late { " (late)" } else { "" }),
            other => println!("         {other:?}"),
        }
    }
    let mut left: Vec<_> = s.waiting.values().map(|t| t.name).collect();
    left.sort_unstable();
    println!("left: {left:?}, now {:?}, {} done", s.now, s.done.len());
}
