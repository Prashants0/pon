mod error;
mod spec;

pub use error::ArgError;
pub use spec::Spec;

use std::collections::BTreeMap;
use std::str::FromStr;

pub struct Command {
    name: &'static str,
    about: &'static str,
    specs: Vec<Spec>,
    positional: Option<(&'static str, bool)>,
}

#[derive(Debug, Default)]
pub struct Matches {
    values: BTreeMap<&'static str, Vec<String>>,
    switches: Vec<&'static str>,
    positionals: Vec<String>,
}

impl Matches {
    pub fn is_set(&self, name: &str) -> bool {
        self.switches.iter().any(|s| *s == name)
    }
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).and_then(|v| v.last()).map(String::as_str)
    }
    pub fn values<'m>(&'m self, name: &str) -> impl Iterator<Item = &'m str> + 'm {
        self.values.get(name).into_iter().flatten().map(String::as_str)
    }
    pub fn positionals(&self) -> &[String] {
        &self.positionals
    }
    pub fn parsed<T>(&self, name: &str) -> Result<Option<T>, ArgError>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        self.value(name)
            .map(|text| text.parse::<T>().map_err(|e| ArgError::Invalid { name: name.to_string(), value: text.to_string(), reason: e.to_string() }))
            .transpose()
    }
}

impl Command {
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Command { name, about, specs: Vec::new(), positional: None }
    }
    pub fn flag(mut self, spec: Spec) -> Self {
        self.specs.push(spec);
        self
    }
    pub fn positional(mut self, name: &'static str, required: bool) -> Self {
        self.positional = Some((name, required));
        self
    }

    fn by_long(&self, name: &str) -> Result<&Spec, ArgError> {
        self.specs.iter().find(|s| s.long == name).ok_or_else(|| ArgError::Unknown(format!("--{name}")))
    }
    fn by_short(&self, c: char) -> Result<&Spec, ArgError> {
        self.specs.iter().find(|s| s.short == c).ok_or_else(|| ArgError::Unknown(format!("-{c}")))
    }

    fn store(&self, m: &mut Matches, spec: &Spec, value: Option<String>, args: &mut dyn Iterator<Item = String>) -> Result<(), ArgError> {
        if !spec.takes_value() {
            if value.is_some() {
                return Err(ArgError::NoValueWanted(spec.long.to_string()));
            }
            if !m.switches.contains(&spec.long) {
                m.switches.push(spec.long);
            }
            return Ok(());
        }
        let value = match value {
            Some(v) => v,
            None => args.next().ok_or_else(|| ArgError::MissingValue(spec.long.to_string()))?,
        };
        let slot = m.values.entry(spec.long).or_default();
        if !spec.repeat && !slot.is_empty() {
            return Err(ArgError::Repeated(spec.long.to_string()));
        }
        slot.push(value);
        Ok(())
    }

    pub fn parse<'a>(&self, args: impl IntoIterator<Item = &'a str>) -> Result<Matches, ArgError> {
        let mut args = args.into_iter().map(str::to_string);
        let mut m = Matches::default();
        let mut only_positionals = false;
        while let Some(arg) = args.next() {
            if only_positionals || arg == "-" || !arg.starts_with('-') {
                m.positionals.push(arg);
            } else if arg == "--" {
                only_positionals = true;
            } else if arg == "--help" || arg == "-h" {
                return Err(ArgError::HelpWanted);
            } else if let Some(long) = arg.strip_prefix("--") {
                let (name, value) = match long.split_once('=') {
                    Some((n, v)) => (n, Some(v.to_string())),
                    None => (long, None),
                };
                self.store(&mut m, self.by_long(name)?, value, &mut args)?;
            } else {
                let mut letters = arg[1..].chars();
                while let Some(c) = letters.next() {
                    let spec = self.by_short(c)?;
                    if spec.takes_value() {
                        let rest = letters.as_str();
                        let rest = rest.strip_prefix('=').unwrap_or(rest);
                        self.store(&mut m, spec, (!rest.is_empty()).then(|| rest.to_string()), &mut args)?;
                        break;
                    }
                    self.store(&mut m, spec, None, &mut args)?;
                }
            }
        }
        for spec in &self.specs {
            if let (Some(default), false) = (spec.default, m.values.contains_key(spec.long)) {
                m.values.insert(spec.long, vec![default.to_string()]);
            }
        }
        if let Some((name, true)) = self.positional {
            if m.positionals.is_empty() {
                return Err(ArgError::MissingPositional(name));
            }
        }
        Ok(m)
    }

    pub fn help(&self) -> String {
        let mut out = format!("{} - {}\n\nusage: {} [options]", self.name, self.about, self.name);
        if let Some((name, required)) = self.positional {
            out += &if required { format!(" {name}...") } else { format!(" [{name}...]") };
        }
        out += "\n\noptions:\n";
        let lefts: Vec<String> = self.specs.iter().map(Spec::usage).collect();
        let width = lefts.iter().map(String::len).max().unwrap_or(0);
        for (spec, left) in self.specs.iter().zip(&lefts) {
            out += &format!("  {left:<width$}  {}", spec.help);
            if let Some(d) = spec.default {
                out += &format!(" [default: {d}]");
            }
            if spec.repeat {
                out += " (may be given several times)";
            }
            out.push('\n');
        }
        out
    }
}
