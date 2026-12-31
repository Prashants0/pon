use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgError {
    Unknown(String),
    MissingValue(String),
    NoValueWanted(String),
    Repeated(String),
    MissingPositional(&'static str),
    Invalid { name: String, value: String, reason: String },
    HelpWanted,
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgError::Unknown(flag) => write!(f, "unknown option `{flag}`"),
            ArgError::MissingValue(name) => write!(f, "`--{name}` needs a value"),
            ArgError::NoValueWanted(name) => write!(f, "`--{name}` takes no value"),
            ArgError::Repeated(name) => write!(f, "`--{name}` is given twice"),
            ArgError::MissingPositional(name) => write!(f, "at least one {name} is needed"),
            ArgError::Invalid { name, value, reason } => write!(f, "`--{name} {value}`: {reason}"),
            ArgError::HelpWanted => f.write_str("help"),
        }
    }
}

impl std::error::Error for ArgError {}
