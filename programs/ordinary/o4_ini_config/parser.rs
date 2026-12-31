use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum SyntaxError {
    UnclosedSection(usize),
    EmptySection(usize),
    MissingEquals(usize),
    Duplicate { line: usize, key: String },
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnclosedSection(l) => write!(f, "line {l}: `]` is missing"),
            Self::EmptySection(l) => write!(f, "line {l}: a section needs a name"),
            Self::MissingEquals(l) => write!(f, "line {l}: expected `key = value`"),
            Self::Duplicate { line, key } => write!(f, "line {line}: `{key}` is set twice"),
        }
    }
}

/// One `key = value` with where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry<'t> {
    pub section: &'t str,
    pub key: &'t str,
    pub value: &'t str,
    pub line: usize,
}

fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' | '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

fn unquote(value: &str) -> &str {
    value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value)
}

pub fn parse(text: &str) -> Result<Vec<Entry<'_>>, SyntaxError> {
    let mut entries: Vec<Entry<'_>> = Vec::new();
    let mut section = "";
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest.strip_suffix(']').ok_or(SyntaxError::UnclosedSection(line_no))?.trim();
            if name.is_empty() {
                return Err(SyntaxError::EmptySection(line_no));
            }
            section = name;
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(SyntaxError::MissingEquals(line_no))?;
        let (key, value) = (key.trim(), unquote(value.trim()));
        if entries.iter().any(|e| e.section == section && e.key == key) {
            return Err(SyntaxError::Duplicate { line: line_no, key: key.to_string() });
        }
        entries.push(Entry { section, key, value, line: line_no });
    }
    Ok(entries)
}
