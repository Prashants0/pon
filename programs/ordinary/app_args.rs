//! A command-line parser with subcommands, typed options and generated help.
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::{self, Debug, Display};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone, Copy)]
enum Arity { Flag, One { default: Option<&'static str> }, Many }

#[derive(Debug, Clone)]
struct Opt { long: &'static str, short: Option<char>, arity: Arity, help: &'static str }

#[derive(Debug, Default)]
struct Command { name: &'static str, about: &'static str, options: Vec<Opt>, positional: Vec<&'static str>, children: Vec<Command> }

#[derive(Debug, PartialEq)]
enum ArgError { Unknown { given: String, near: Option<&'static str> }, NeedsValue(&'static str), Value { option: String, value: String, why: String }, Missing(&'static str), Extra(String), NotText(OsString), Help(String) }
impl Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgError::Unknown { given, near: Some(n) } => write!(f, "unknown argument {given}; did you mean {n}?"),
            ArgError::Unknown { given, near: None } => write!(f, "unknown argument {given}"),
            ArgError::NeedsValue(o) => write!(f, "--{o} needs a value"),
            ArgError::Value { option, value, why } => write!(f, "{option}: {value:?}: {why}"),
            ArgError::Missing(p) => write!(f, "<{p}> is missing"),
            ArgError::Extra(a) => write!(f, "{a:?} is too much"),
            ArgError::NotText(o) => write!(f, "{o:?} is not text"),
            ArgError::Help(h) => f.write_str(h),
        }
    }
}

#[derive(Debug, Default)]
struct Matches { path: Vec<&'static str>, values: BTreeMap<&'static str, Vec<String>>, flags: BTreeMap<&'static str, u8>, positional: BTreeMap<&'static str, String> }
impl Matches {
    fn get<T>(&self, name: &str) -> Result<Option<T>, ArgError> where T: FromStr, T::Err: Display {
        self.values.get(name).and_then(|v| v.last()).or_else(|| self.positional.get(name)).map(|v| v.parse::<T>().map_err(|e| ArgError::Value { option: name.to_string(), value: v.clone(), why: e.to_string() })).transpose()
    }
    fn all<'m>(&'m self, name: &str) -> impl Iterator<Item = &'m str> + use<'m> { self.values.get(name).into_iter().flatten().map(String::as_str) }
    fn count(&self, name: &str) -> u8 { self.flags.get(name).copied().unwrap_or(0) }
}

fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.bytes().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.bytes().enumerate() { let cost = corner + usize::from(x != y); corner = row[j + 1]; row[j + 1] = cost.min(corner + 1).min(row[j] + 1); }
    }
    row[b.len()]
}

impl Command {
    fn new(name: &'static str, about: &'static str) -> Self { Command { name, about, ..Default::default() } }
    fn opt(mut self, long: &'static str, short: impl Into<Option<char>>, arity: Arity, help: &'static str) -> Self { self.options.push(Opt { long, short: short.into(), arity, help }); self }
    fn arg(mut self, name: &'static str) -> Self { self.positional.push(name); self }
    fn child(mut self, c: Command) -> Self { self.children.push(c); self }
    fn help(&self) -> String {
        let mut s = format!("{} - {}\n", self.name, self.about);
        for p in &self.positional { s += &format!("  <{p}>\n"); }
        let lines: Vec<(String, &str)> = self.options.iter().map(|o| (format!("{}--{}{}", o.short.map(|c| format!("-{c}, ")).unwrap_or_else(|| " ".repeat(4)), o.long, if let Arity::Flag = o.arity { "" } else { " <v>" }), o.help)).chain(self.children.iter().map(|c| (c.name.to_string(), c.about))).collect();
        let w = lines.iter().map(|(l, _)| l.len()).max().unwrap_or(0);
        for ((l, h), d) in lines.iter().zip(self.options.iter().map(|o| if let Arity::One { default: Some(d) } = o.arity { format!(" [{d}]") } else { String::new() }).chain(std::iter::repeat(String::new()))) { s += &format!("  {l:w$}  {h}{d}\n"); }
        s
    }
    fn parse<I>(&self, args: I) -> Result<Matches, ArgError> where I: IntoIterator, I::Item: Into<OsString> {
        let args: Vec<String> = args.into_iter().map(|a| a.into().into_string().map_err(ArgError::NotText)).collect::<Result<_, _>>()?;
        let mut m = Matches::default();
        self.walk(&mut args.into_iter(), &mut m)?;
        Ok(m)
    }
    fn walk(&self, args: &mut dyn Iterator<Item = String>, m: &mut Matches) -> Result<(), ArgError> {
        m.path.push(self.name);
        let mut free = self.positional.iter();
        let mut only_free = false;
        while let Some(a) = args.next() {
            if only_free || !a.starts_with('-') || a == "-" {
                if let Some(c) = self.children.iter().find(|c| c.name == a) { return c.walk(args, m) }
                match free.next() { Some(p) => { m.positional.insert(p, a); } None => return Err(ArgError::Extra(a)) }
                continue;
            }
            if a == "--" { only_free = true; continue }
            if matches!(a.as_str(), "-h" | "--help") { return Err(ArgError::Help(self.help())) }
            let (found, mut value): (Vec<&Opt>, Option<String>) = if let Some(long) = a.strip_prefix("--") {
                let (name, v) = long.split_once('=').map_or((long, None), |(n, v)| (n, Some(v.to_owned())));
                (self.options.iter().filter(|o| o.long == name).collect(), v)
            } else {
                (a.chars().skip(1).map_while(|c| self.options.iter().find(|o| o.short == Some(c))).collect(), None)
            };
            if found.is_empty() || (!a.starts_with("--") && found.len() + 1 < a.len()) {
                let near = self.options.iter().map(|o| (distance(o.long, a.trim_start_matches('-')), o.long)).min().filter(|(d, _)| *d <= 2).map(|(_, n)| n);
                return Err(ArgError::Unknown { given: a, near });
            }
            for o in found {
                match o.arity {
                    Arity::Flag => *m.flags.entry(o.long).or_default() += 1,
                    Arity::One { .. } | Arity::Many => { let v = value.take().or_else(|| args.next()).ok_or(ArgError::NeedsValue(o.long))?; m.values.entry(o.long).or_default().push(v); }
                }
            }
        }
        for o in &self.options { if let Arity::One { default: Some(d) } = o.arity { m.values.entry(o.long).or_insert_with(|| vec![d.to_string()]); } }
        free.next().map_or(Ok(()), |p| Err(ArgError::Missing(p)))
    }
}

fn main() {
    let app = Command::new("tool", "does things")
        .opt("verbose", 'v', Arity::Flag, "say more")
        .child(Command::new("build", "build a project").arg("path").opt("jobs", 'j', Arity::One { default: Some("4") }, "how many at once").opt("define", 'D', Arity::Many, "a name").opt("release", None, Arity::Flag, "faster"))
        .child(Command::new("clean", "remove files"));
    let lines = ["-vv build . -j 8 -D a --define=b=c --release", "build src/x", "build", "build a b", "build . --jbos 3", "build . -j", "build . -j many", "-x", "clean -h", "build --help", "build -- -strange", "-vz"];
    for line in lines {
        let result = app.parse(line.split(' ')).and_then(|m| {
            let jobs = m.get::<u16>("jobs")?;
            let path: Option<PathBuf> = m.get("path")?;
            Ok(format!("{:?} v={} jobs={jobs:?} path={path:?} defines={:?} release={}", m.path, m.count("verbose"), m.all("define").collect::<Vec<_>>(), m.count("release") > 0))
        });
        match result { Ok(s) => println!("{line}\n    {s}"), Err(e) => println!("{line}\n    error: {e}") }
    }
}
