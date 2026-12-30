//! Checks that give errors instead of panics: `ensure!`, `bail!`, `assert_matches!`, `try_or!`.
use std::collections::HashMap;
use std::fmt;
use std::num::ParseIntError;

#[derive(Debug)]
enum BankError {
    NoAccount(String),
    TooLittle { needed: u64, there: u64 },
    BadNumber(ParseIntError),
    Other(String),
}

impl fmt::Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use BankError::*;
        match self {
            NoAccount(name) => write!(f, "no account {name}"),
            TooLittle { needed, there } => write!(f, "{needed} needed, only {there} there"),
            BadNumber(e) => write!(f, "bad number: {e}"),
            Other(s) => f.write_str(s),
        }
    }
}
impl std::error::Error for BankError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self { BankError::BadNumber(e) => Some(e), _ => None }
    }
}
macro_rules! impl_from {
    ($($from:ty => $variant:ident),*) => { $(impl From<$from> for BankError { fn from(e: $from) -> Self { BankError::$variant(e) } })* };
}
impl_from!(ParseIntError => BadNumber, String => Other);

type Result<T> = std::result::Result<T, BankError>;

macro_rules! bail {
    ($e:expr) => { return Err($e.into()) };
    ($fmt:literal, $($arg:tt)*) => { return Err(BankError::Other(format!($fmt, $($arg)*))) };
}
macro_rules! ensure {
    ($cond:expr, $($rest:tt)+) => { if !$cond { bail!($($rest)+); } };
    ($cond:expr) => { ensure!($cond, "it does not hold that {}", stringify!($cond)) };
}

#[derive(Default)]
struct Bank {
    accounts: HashMap<String, u64>,
    done: usize,
}

impl Bank {
    fn account(&mut self, name: &str) -> Result<&mut u64> {
        self.accounts.get_mut(name).ok_or_else(|| BankError::NoAccount(name.to_string()))
    }
    fn command(&mut self, line: &str) -> Result<String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let answer = match words[..] {
            ["open", name] => {
                ensure!(!self.accounts.contains_key(name), "{name} is there already, with {}", self.accounts[name]);
                self.accounts.insert(name.into(), 0);
                format!("opened {name}")
            }
            ["put", name, n] => {
                let n: u64 = n.parse()?;
                ensure!(n > 0);
                let a = self.account(name)?;
                *a += n;
                format!("{name} has {a}")
            }
            ["move", from, to, n] => {
                let n = n.parse::<u64>()?;
                self.account(to)?;
                let a = self.account(from)?;
                ensure!(*a >= n, BankError::TooLittle { needed: n, there: *a });
                *a -= n;
                *self.account(to)? += n;
                format!("moved {n}")
            }
            [] => bail!("nothing was said".to_string()),
            [what, ..] => bail!("{what:?} is not known, nor its {} words", words.len() - 1),
        };
        self.done += 1;
        Ok(answer)
    }
}

fn main() {
    let mut bank = Bank::default();
    let script = "open ann\nopen bob\nput ann 100\nput ann 0\nput ann x\nmove ann bob 30\nmove bob ann 31\nopen ann\nput eve 1\nsteal ann 5\n\nmove ann eve 1";
    for line in script.lines() {
        match bank.command(line) {
            Ok(s) => println!("> {line}\n{s}"),
            Err(e) => {
                println!("> {line}\nerror: {e}");
                if let Some(s) = std::error::Error::source(&e) { println!("  because: {s}"); }
            }
        }
    }
    let mut left: Vec<_> = bank.accounts.into_iter().collect();
    left.sort();
    println!("{left:?} after {}", bank.done);
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! assert_matches {
        ($e:expr, $(|)? $( $pattern:pat_param )|+ $( if $guard: expr )? $(,)?) => {
            match $e {
                $( $pattern )|+ $( if $guard )? => {}
                ref e => panic!("assertion failed: `{:?}` does not match `{}`", e, stringify!($($pattern)|+ $(if $guard)?)),
            }
        };
    }
    fn bank() -> Bank {
        let mut b = Bank::default();
        for c in ["open a", "open b", "put a 10"] { b.command(c).unwrap(); }
        b
    }

    #[test]
    fn too_little() {
        assert_matches!(bank().command("move a b 11"), Err(BankError::TooLittle { needed: 11, there }) if there == 10);
        assert_matches!(bank().command("move a b 10"), Ok(s) if s == "moved 10");
    }
    #[test]
    fn bad_numbers() {
        assert_matches!(bank().command("put a -1"), Err(BankError::BadNumber(_)) | Err(BankError::Other(_)));
    }
    #[test]
    #[should_panic(expected = "does not match `Ok(_)`")]
    fn message() { assert_matches!(bank().command("x").map_err(|e| e.to_string()), Ok(_)); }
}
