use crate::parser::{self, Entry, SyntaxError};
use crate::value::FromValue;
use std::fmt;

#[derive(Debug)]
pub enum ConfigError {
    Syntax(SyntaxError),
    Missing { section: String, key: String },
    Invalid { line: usize, key: String, value: String, expected: &'static str },
}

impl From<SyntaxError> for ConfigError {
    fn from(e: SyntaxError) -> Self {
        ConfigError::Syntax(e)
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Syntax(e) => write!(f, "syntax: {e}"),
            ConfigError::Missing { section, key } if section.is_empty() => write!(f, "`{key}` is missing"),
            ConfigError::Missing { section, key } => write!(f, "`{key}` is missing in [{section}]"),
            ConfigError::Invalid { line, key, value, expected } => {
                write!(f, "line {line}: `{key}` is `{value}`, expected {expected}")
            }
        }
    }
}

pub struct Config<'t> {
    entries: Vec<Entry<'t>>,
}

impl<'t> Config<'t> {
    pub fn parse(text: &'t str) -> Result<Self, ConfigError> {
        Ok(Config { entries: parser::parse(text)? })
    }

    fn find(&self, section: &str, key: &str) -> Option<&Entry<'t>> {
        self.entries.iter().find(|e| e.section == section && e.key == key)
    }

    pub fn raw(&self, section: &str, key: &str) -> Option<&'t str> {
        self.find(section, key).map(|e| e.value)
    }

    fn convert<T: FromValue>(entry: &Entry<'t>) -> Result<T, ConfigError> {
        T::from_value(entry.value).ok_or_else(|| ConfigError::Invalid {
            line: entry.line,
            key: entry.key.to_string(),
            value: entry.value.to_string(),
            expected: T::EXPECTED,
        })
    }

    pub fn get<T: FromValue>(&self, section: &str, key: &str) -> Result<T, ConfigError> {
        match self.find(section, key) {
            Some(entry) => Self::convert(entry),
            None => Err(ConfigError::Missing { section: section.to_string(), key: key.to_string() }),
        }
    }

    pub fn get_or<T: FromValue>(&self, section: &str, key: &str, default: T) -> Result<T, ConfigError> {
        self.find(section, key).map_or(Ok(default), Self::convert)
    }

    pub fn list(&self, section: &str, key: &str) -> Vec<String> {
        self.raw(section, key)
            .map(|v| v.split(',').map(|part| part.trim().to_string()).filter(|p| !p.is_empty()).collect())
            .unwrap_or_default()
    }

    pub fn sections(&self) -> impl Iterator<Item = &'t str> + '_ {
        let mut seen: Vec<&str> = Vec::new();
        self.entries.iter().filter_map(move |e| {
            if seen.contains(&e.section) {
                None
            } else {
                seen.push(e.section);
                Some(e.section)
            }
        })
    }

    pub fn entries<'s>(&'s self, section: &'s str) -> impl Iterator<Item = (&'t str, &'t str)> + 's {
        self.entries.iter().filter(move |e| e.section == section).map(|e| (e.key, e.value))
    }
}
