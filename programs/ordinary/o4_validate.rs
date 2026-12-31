// Checks on a sign-up form, built from small rules that are joined: `impl Trait` in and out, closures that borrow.
use std::collections::HashSet;
use std::fmt::Display;

trait Rule<T: ?Sized> {
    fn check(&self, value: &T) -> Result<(), String>;

    fn and<R: Rule<T>>(self, other: R) -> And<Self, R>
    where
        Self: Sized,
    {
        And(self, other)
    }
    fn or<R: Rule<T>>(self, other: R) -> Or<Self, R>
    where
        Self: Sized,
    {
        Or(self, other)
    }
}

impl<T: ?Sized, F: Fn(&T) -> Result<(), String>> Rule<T> for F {
    fn check(&self, value: &T) -> Result<(), String> {
        self(value)
    }
}

struct And<A, B>(A, B);
struct Or<A, B>(A, B);

impl<T: ?Sized, A: Rule<T>, B: Rule<T>> Rule<T> for And<A, B> {
    fn check(&self, value: &T) -> Result<(), String> {
        self.0.check(value)?;
        self.1.check(value)
    }
}

impl<T: ?Sized, A: Rule<T>, B: Rule<T>> Rule<T> for Or<A, B> {
    fn check(&self, value: &T) -> Result<(), String> {
        match self.0.check(value) {
            Ok(()) => Ok(()),
            Err(first) => self.1.check(value).map_err(|second| format!("{first}, and {second}")),
        }
    }
}

fn length(range: std::ops::RangeInclusive<usize>) -> impl Rule<str> {
    move |s: &str| {
        let n = s.chars().count();
        if range.contains(&n) { Ok(()) } else { Err(format!("must have {} to {} characters, has {n}", range.start(), range.end())) }
    }
}

fn only(what: &'static str, allowed: impl Fn(char) -> bool) -> impl Rule<str> {
    move |s: &str| match s.chars().find(|&c| !allowed(c)) {
        None => Ok(()),
        Some(c) => Err(format!("may hold only {what}, not {c:?}")),
    }
}

fn has(what: &'static str, wanted: fn(char) -> bool) -> impl Rule<str> {
    move |s: &str| if s.chars().any(wanted) { Ok(()) } else { Err(format!("needs {what}")) }
}

fn not_in<'a>(taken: &'a HashSet<String>) -> impl Rule<str> + 'a {
    move |s: &str| if taken.contains(&s.to_lowercase()) { Err(format!("`{s}` is taken")) } else { Ok(()) }
}

fn between<T: PartialOrd + Display + Copy>(low: T, high: T) -> impl Rule<T> {
    move |v: &T| if *v >= low && *v <= high { Ok(()) } else { Err(format!("must be between {low} and {high}, is {v}")) }
}

fn email() -> impl Rule<str> {
    |s: &str| {
        let (name, domain) = s.split_once('@').ok_or("needs an `@`")?;
        if name.is_empty() {
            return Err("nothing before the `@`".to_string());
        }
        let labels: Vec<&str> = domain.split('.').collect();
        if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
            return Err(format!("`{domain}` is not a domain"));
        }
        Ok(())
    }
}

fn each<T, R: Rule<T>>(rule: R) -> impl Rule<[T]> {
    move |items: &[T]| {
        for (i, item) in items.iter().enumerate() {
            rule.check(item).map_err(|e| format!("item {}: {e}", i + 1))?;
        }
        Ok(())
    }
}

fn boxed<'a, T: ?Sized + 'a>(rules: Vec<Box<dyn Rule<T> + 'a>>) -> impl Rule<T> + 'a {
    move |v: &T| {
        let errors: Vec<String> = rules.iter().filter_map(|r| r.check(v).err()).collect();
        if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
    }
}

struct SignUp<'a> {
    name: &'a str,
    email: &'a str,
    password: &'a str,
    age: u8,
    tags: Vec<String>,
    discount: f64,
}

#[derive(Default)]
struct Report {
    errors: Vec<(&'static str, String)>,
}

impl Report {
    fn field<T: ?Sized>(&mut self, field: &'static str, value: &T, rule: &impl Rule<T>) -> &mut Self {
        if let Err(e) = rule.check(value) {
            self.errors.push((field, e));
        }
        self
    }
}

fn main() {
    let taken: HashSet<String> = ["admin", "root", "ann"].iter().map(|s| s.to_string()).collect();
    let name_rule = length(3..=12).and(only("letters, digits and `_`", |c| c.is_alphanumeric() || c == '_')).and(not_in(&taken));
    let password_rule = boxed(vec![
        Box::new(length(8..=64)),
        Box::new(has("a digit", |c| c.is_ascii_digit())),
        Box::new(has("an upper-case letter", char::is_uppercase)),
        Box::new(has("a sign", |c| !c.is_alphanumeric()).or(length(16..=64))),
    ]);
    let tag_rule = each(|t: &String| length(1..=8).and(only("lower-case letters", char::is_lowercase)).check(t));
    let age_rule = between(13u8, 120);
    let discount_rule = between(0.0, 0.5).or(|d: &f64| if *d == 1.0 { Ok(()) } else { Err("or exactly 1".to_string()) });
    let mail_rule = email().and(length(5..=40));

    let forms = [
        SignUp { name: "bob_42", email: "bob@example.org", password: "Tr1cky-pass", age: 30, tags: vec!["rust".into(), "tovi".into()], discount: 0.25 },
        SignUp { name: "Ann", email: "ann@", password: "short", age: 12, tags: vec!["ok".into(), "Too-Long-Tag".into(), "".into()], discount: 0.75 },
        SignUp { name: "x", email: "no-at-sign", password: "alllowercaseandlongenough1", age: 200, tags: vec![], discount: 1.0 },
        SignUp { name: "žofie_ñ", email: "ž@ñ.example", password: "NoDigitsButVeryLongIndeed", age: 13, tags: vec!["ü".into()], discount: -0.1 },
        SignUp { name: "has space", email: "@example.org", password: "12345678", age: 120, tags: vec!["a1".into()], discount: 0.5 },
        SignUp { name: "way_too_long_name", email: "a@b..c", password: "A1!", age: 50, tags: vec!["abcdefghi".into()], discount: f64::NAN },
    ];
    for (i, form) in forms.iter().enumerate() {
        let mut report = Report::default();
        report
            .field("name", form.name, &name_rule)
            .field("email", form.email, &mail_rule)
            .field("password", form.password, &password_rule)
            .field("age", &form.age, &age_rule)
            .field("tags", form.tags.as_slice(), &tag_rule)
            .field("discount", &form.discount, &discount_rule);
        if report.errors.is_empty() {
            println!("form {}: fine", i + 1);
        } else {
            println!("form {}: {} faults", i + 1, report.errors.len());
            for (field, error) in &report.errors {
                println!("  {field:<8} {error}");
            }
        }
    }
    let never = |_: &i32| Err::<(), _>("never".to_string());
    let always = |_: &i32| Ok(());
    println!("{:?} {:?} {:?} {:?}", never.or(always).check(&1), always.and(never).check(&1), never.or(never).check(&1), always.or(never).and(always).check(&1));
}
