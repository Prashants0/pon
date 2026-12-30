use std::fmt;
trait Machine: Clone {
    fn apply(&mut self, event: &str) -> Result<String, String>;
    fn describe(&self) -> String;
}
#[derive(Clone, Default, Debug)]
struct Scheduler {
    jobs: Vec<(u32, String)>,
    clock: u32,
}
impl Machine for Scheduler {
    fn describe(&self) -> String {
        format!("{self:?}")
    }
    fn apply(&mut self, event: &str) -> Result<String, String> {
        let parts: Vec<_> = event.split_whitespace().collect();

        match parts.as_slice() {
            ["after", delay, task] => {
                let delta =
                    delay.parse::<u32>().map_err(|_| "bad delay")?;
                self.jobs.push((self.clock + delta, task.to_string()));
                self.jobs.sort_by_key(|job| job.0);
                Ok(format!("pending {}", self.jobs.len()))
            }
            ["next"] if !self.jobs.is_empty() => {
                let (t, name) = self.jobs.remove(0);
                self.clock = t;
                Ok(format!("ran {name} at {t}"))
            }
            ["cancel", task] => {
                self.jobs.retain(|(_, k)| k != task);
                Ok("cancelled".to_owned())
            }
            _ => Err("no matching action".to_string()),
        }
    }
}
struct History<M> {
    current: M,
    undo: Vec<M>,
    audit: Vec<String>,
}
impl<M: Machine> History<M> {
    fn new(current: M) -> Self {
        Self {
            current,
            undo: Vec::new(),
            audit: Vec::new(),
        }
    }
    fn execute(&mut self, input: &str) -> Result<(), String> {
        if input == "undo" {
            self.current = self
                .undo
                .pop()
                .ok_or_else(|| "no history".to_string())?;
            self.audit.push("undo".to_string());
            return Ok(());
        }
        let mut next = self.current.clone();
        let response = next.apply(input)?;
        self.undo.push(self.current.clone());
        self.current = next;
        self.audit.push(format!("{input} -> {response}"));
        Ok(())
    }
    fn batch(&mut self, lines: &str) -> usize {
        let mut failed = 0;
        for line in lines.lines() {
            let text = line.trim();
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            if let Err(reason) = self.execute(text) {
                failed += 1;
                self.audit.push(format!("rejected {text}: {reason}"));
            }
        }
        failed
    }
}
impl<M: Machine> fmt::Display for History<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, line) in self.audit.iter().enumerate() {
            writeln!(f, "{}. {}", i + 1, line)?;
        }
        write!(
            f,
            "state {} ({} revisions)",
            self.current.describe(),
            self.undo.len()
        )
    }
}
const DEMO: &str = "after 8 send\nafter 3 read\nnext\nafter 1 sync\nnext\nundo\ncancel sync\nnext";
fn main() {
    let mut log = History::new(Scheduler::default());
    let failures = log.batch(DEMO);
    println!("{log}");
    println!("{failures} failures");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollback() {
        let mut h = History::new(Scheduler::default());
        let initial = h.current.describe();
        h.execute(DEMO.lines().next().unwrap()).unwrap();
        h.execute("undo").unwrap();
        assert_eq!(h.current.describe(), initial);
        assert!(h.undo.is_empty());
    }
    #[test]
    fn invalid() {
        let mut h = History::new(Scheduler::default());
        let before = h.current.describe();
        assert!(h.execute("???").is_err());
        assert_eq!(before, h.current.describe());
        assert_eq!(h.audit.len(), 0);
    }
    #[test]
    fn comments() {
        let mut h = History::new(Scheduler::default());
        assert_eq!(h.batch("# ignored\n\n"), 0);
        assert!(h.audit.is_empty());
    }
    #[test]
    fn replay() {
        let mut a = History::new(Scheduler::default());
        let mut b = History::new(Scheduler::default());
        assert_eq!(a.batch(DEMO), b.batch(DEMO));
        assert_eq!(a.audit, b.audit);
        assert_eq!(a.current.describe(), b.current.describe());
    }

    #[test]
    fn blank_history() {
        let mut h = History::new(Scheduler::default());
        assert!(h.execute("undo").is_err());
        assert!(h.undo.is_empty());
        assert!(h.audit.is_empty());
    }

    #[test]
    fn full_rollback() {
        let mut h = History::new(Scheduler::default());
        let initial = h.current.describe();
        h.batch(DEMO);
        while !h.undo.is_empty() {
            h.execute("undo").unwrap();
        }
        assert_eq!(h.current.describe(), initial);
    }
}
