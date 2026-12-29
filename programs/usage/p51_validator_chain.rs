trait Rule<T: ?Sized> {
    fn check(&self, val: &T) -> Result<(), String>;
}

struct MinLen(usize);
impl Rule<str> for MinLen {
    fn check(&self, val: &str) -> Result<(), String> {
        if val.len() >= self.0 {
            Ok(())
        } else {
            Err(format!("length {} < {}", val.len(), self.0))
        }
    }
}

struct MaxLen(usize);
impl Rule<str> for MaxLen {
    fn check(&self, val: &str) -> Result<(), String> {
        if val.len() <= self.0 {
            Ok(())
        } else {
            Err(format!("length {} > {}", val.len(), self.0))
        }
    }
}

struct HasDigit;
impl Rule<str> for HasDigit {
    fn check(&self, val: &str) -> Result<(), String> {
        if val.chars().any(|c| c.is_ascii_digit()) {
            Ok(())
        } else {
            Err("must contain a digit".to_string())
        }
    }
}

struct NoSpaces;
impl Rule<str> for NoSpaces {
    fn check(&self, val: &str) -> Result<(), String> {
        if !val.chars().any(|c| c.is_whitespace()) {
            Ok(())
        } else {
            Err("must not contain whitespace".to_string())
        }
    }
}

struct And<A, B>(A, B);
impl<T: ?Sized, A: Rule<T>, B: Rule<T>> Rule<T> for And<A, B> {
    fn check(&self, val: &T) -> Result<(), String> {
        self.0.check(val)?;
        self.1.check(val)
    }
}

struct Or<A, B>(A, B);
impl<T: ?Sized, A: Rule<T>, B: Rule<T>> Rule<T> for Or<A, B> {
    fn check(&self, val: &T) -> Result<(), String> {
        match self.0.check(val) {
            Ok(()) => Ok(()),
            Err(e1) => self.1.check(val).map_err(|e2| format!("({e1}) and ({e2})")),
        }
    }
}

struct StartsWith(char);
impl Rule<str> for StartsWith {
    fn check(&self, val: &str) -> Result<(), String> {
        if val.starts_with(self.0) {
            Ok(())
        } else {
            Err(format!("must start with '{}'", self.0))
        }
    }
}

fn validate_all<R: Rule<str>>(rule: &R, inputs: &[&str]) {
    for &s in inputs {
        match rule.check(s) {
            Ok(()) => println!("PASS '{s}'"),
            Err(e) => println!("FAIL '{s}': {e}"),
        }
    }
}

fn main() {
    let password_rule = And(And(MinLen(6), MaxLen(16)), And(HasDigit, NoSpaces));
    let prefix_or_digit = Or(StartsWith('@'), HasDigit);

    println!("=== password rule ===");
    validate_all(&password_rule, &["abc", "abcdef", "abc123", "has space1", "validPass99"]);

    println!("=== prefix_or_digit ===");
    validate_all(&prefix_or_digit, &["@admin", "user42", "plain"]);
}
