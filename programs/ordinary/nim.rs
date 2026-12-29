use std::fmt;
trait Machine: Clone {
    fn apply(&mut self, event: &str) -> Result<String, String>;
    fn describe(&self) -> String;
}
#[derive(Clone, Default, Debug)]
struct Nim {
    remaining: u32,
    turn: usize,
}
impl Machine for Nim {
    fn describe(&self) -> String {
        format!("{self:?}")
    }
    fn apply(&mut self, event: &str) -> Result<String, String> {
        let parts: Vec<_> = event.split_whitespace().collect();

        match parts.as_slice() {
            ["start", n] if self.remaining == 0 => {
                self.remaining =
                    n.parse().map_err(|_| "invalid pile")?;
                self.turn = 1;
            }
            ["take", n] => {
                let k = n.parse::<u32>().map_err(|_| "invalid move")?;
                if !(1..=3).contains(&k) || k > self.remaining {
                    return Err("illegal move".into());
                }
                self.remaining -= k;
                if self.remaining == 0 {
                    return Ok(format!("player {} wins", self.turn));
                }
                self.turn = 3 - self.turn;
            }
            _ => return Err("unknown move".into()),
        }
        Ok(format!("{} left, player {} up", self.remaining, self.turn))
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
const DEMO: &str =
    "start 8\ntake 3\ntake 4\ntake 2\ntake 3\nundo\ntake 1\ntake 2";
fn main() {
    let mut log = History::new(Nim::default());
    let failures = log.batch(DEMO);
    println!("{log}");
    println!("{failures} failures");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollback() {
        let mut h = History::new(Nim::default());
        let initial = h.current.describe();
        h.execute(DEMO.lines().next().unwrap()).unwrap();
        h.execute("undo").unwrap();
        assert_eq!(h.current.describe(), initial);
        assert!(h.undo.is_empty());
    }
    #[test]
    fn invalid() {
        let mut h = History::new(Nim::default());
        let before = h.current.describe();
        assert!(h.execute("???").is_err());
        assert_eq!(before, h.current.describe());
        assert_eq!(h.audit.len(), 0);
    }
    #[test]
    fn comments() {
        let mut h = History::new(Nim::default());
        assert_eq!(h.batch("# ignored\n\n"), 0);
        assert!(h.audit.is_empty());
    }
    #[test]
    fn replay() {
        let mut a = History::new(Nim::default());
        let mut b = History::new(Nim::default());
        assert_eq!(a.batch(DEMO), b.batch(DEMO));
        assert_eq!(a.audit, b.audit);
        assert_eq!(a.current.describe(), b.current.describe());
    }

    #[test]
    fn blank_history() {
        let mut h = History::new(Nim::default());
        assert!(h.execute("undo").is_err());
        assert!(h.undo.is_empty());
        assert!(h.audit.is_empty());
    }

    #[test]
    fn full_rollback() {
        let mut h = History::new(Nim::default());
        let initial = h.current.describe();
        h.batch(DEMO);
        while !h.undo.is_empty() {
            h.execute("undo").unwrap();
        }
        assert_eq!(h.current.describe(), initial);
    }
}
