//! Semantic versions and version requirements (`^1.2`, `~1.2.3`, `>=1, <2`, `1.*`),
//! then picking the best version for each dependency. With unit tests.
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<Identifier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Identifier {
    // Numbers sort before words, as the specification says; the derive gives that order.
    Numeric(u64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    WrongPartCount(usize),
    NotANumber(String),
    LeadingZero(String),
    BadIdentifier(String),
    BadOperator(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("empty version"),
            ParseError::WrongPartCount(n) => write!(f, "expected major.minor.patch, found {n} parts"),
            ParseError::NotANumber(s) => write!(f, "`{s}` is not a number"),
            ParseError::LeadingZero(s) => write!(f, "`{s}` has a leading zero"),
            ParseError::BadIdentifier(s) => write!(f, "`{s}` is not a valid pre-release identifier"),
            ParseError::BadOperator(s) => write!(f, "cannot read the requirement `{s}`"),
        }
    }
}

impl std::error::Error for ParseError {}

fn number(text: &str) -> Result<u64, ParseError> {
    if text.len() > 1 && text.starts_with('0') {
        return Err(ParseError::LeadingZero(text.to_string()));
    }
    text.parse().map_err(|_| ParseError::NotANumber(text.to_string()))
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version { major, minor, patch, pre: Vec::new() }
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    fn triple(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

impl FromStr for Version {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, ParseError> {
        let text = text.trim().trim_start_matches('v');
        if text.is_empty() {
            return Err(ParseError::Empty);
        }
        // Build metadata after `+` does not take part in comparisons.
        let text = text.split('+').next().unwrap();
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        let &[major, minor, patch] = parts.as_slice() else {
            return Err(ParseError::WrongPartCount(parts.len()));
        };
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|id| {
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                        Err(ParseError::BadIdentifier(id.to_string()))
                    } else if id.bytes().all(|b| b.is_ascii_digit()) {
                        number(id).map(Identifier::Numeric)
                    } else {
                        Ok(Identifier::Text(id.to_string()))
                    }
                })
                .collect::<Result<_, _>>()?,
        };
        Ok(Version { major: number(major)?, minor: number(minor)?, patch: number(patch)?, pre })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match id {
                Identifier::Numeric(n) => write!(f, "{n}")?,
                Identifier::Text(t) => f.write_str(t)?,
            }
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.triple().cmp(&other.triple()).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            // A release is newer than its pre-releases.
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.pre.cmp(&other.pre),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Comparator {
    Exact(Version),
    Greater(Version),
    GreaterEq(Version),
    Less(Version),
    LessEq(Version),
}

impl Comparator {
    fn matches(&self, v: &Version) -> bool {
        match self {
            Comparator::Exact(x) => v == x,
            Comparator::Greater(x) => v > x,
            Comparator::GreaterEq(x) => v >= x,
            Comparator::Less(x) => v < x,
            Comparator::LessEq(x) => v <= x,
        }
    }
}

/// All comparators must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    comparators: Vec<Comparator>,
    source: String,
}

/// `1`, `1.2` or `1.2.3`, with `*` or `x` allowed for the missing parts.
fn partial(text: &str) -> Result<(u64, Option<u64>, Option<u64>), ParseError> {
    let mut parts = text.split('.').map(|p| match p {
        "*" | "x" | "X" => Ok(None),
        p => number(p).map(Some),
    });
    let major = parts.next().transpose()?.flatten().ok_or_else(|| ParseError::BadOperator(text.to_string()))?;
    let minor = parts.next().transpose()?.flatten();
    let patch = parts.next().transpose()?.flatten();
    if parts.next().is_some() {
        return Err(ParseError::WrongPartCount(text.split('.').count()));
    }
    Ok((major, minor, patch))
}

impl FromStr for Requirement {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, ParseError> {
        let mut comparators = Vec::new();
        for clause in text.split(',').map(str::trim) {
            let split = clause.find(|c: char| c.is_ascii_digit() || c == '*').ok_or_else(|| ParseError::BadOperator(clause.to_string()))?;
            let (operator, rest) = (clause[..split].trim(), &clause[split..]);
            if rest == "*" && operator.is_empty() {
                continue;
            }
            if rest.contains('-') {
                let version: Version = rest.parse()?;
                if operator == "^" {
                    let upper = Version::new(version.major + 1, 0, 0);
                    comparators.extend([Comparator::GreaterEq(version), Comparator::Less(upper)]);
                    continue;
                }
                comparators.push(match operator {
                    "=" | "" => Comparator::Exact(version),
                    ">" => Comparator::Greater(version),
                    ">=" => Comparator::GreaterEq(version),
                    "<" => Comparator::Less(version),
                    "<=" => Comparator::LessEq(version),
                    _ => return Err(ParseError::BadOperator(clause.to_string())),
                });
                continue;
            }
            let (major, minor, patch) = partial(rest)?;
            let low = Version::new(major, minor.unwrap_or(0), patch.unwrap_or(0));
            let next_minor = Version::new(major, minor.unwrap_or(0) + 1, 0);
            let next_major = Version::new(major + 1, 0, 0);
            let wildcard_upper = if minor.is_none() { next_major.clone() } else { next_minor.clone() };
            match operator {
                "^" | "" if minor.is_some() && patch.is_some() || operator == "^" => {
                    let upper = match (major, minor, patch) {
                        (0, Some(0), Some(patch)) => Version::new(0, 0, patch + 1),
                        (0, Some(minor), _) => Version::new(0, minor + 1, 0),
                        _ => next_major,
                    };
                    comparators.extend([Comparator::GreaterEq(low), Comparator::Less(upper)]);
                }
                "" | "=" if patch.is_none() => comparators.extend([Comparator::GreaterEq(low), Comparator::Less(wildcard_upper)]),
                "~" => comparators.extend([Comparator::GreaterEq(low), Comparator::Less(wildcard_upper)]),
                "=" => comparators.push(Comparator::Exact(low)),
                ">=" => comparators.push(Comparator::GreaterEq(low)),
                "<" => comparators.push(Comparator::Less(low)),
                ">" if patch.is_none() => comparators.push(Comparator::GreaterEq(wildcard_upper)),
                ">" => comparators.push(Comparator::Greater(low)),
                "<=" if patch.is_none() => comparators.push(Comparator::Less(wildcard_upper)),
                "<=" => comparators.push(Comparator::LessEq(low)),
                _ => return Err(ParseError::BadOperator(clause.to_string())),
            }
        }
        Ok(Requirement { comparators, source: text.to_string() })
    }
}

impl Requirement {
    pub fn matches(&self, version: &Version) -> bool {
        // Pre-releases only match when the requirement names a pre-release of the same version.
        if version.is_prerelease() {
            let named = self.comparators.iter().any(|c| {
                let (Comparator::Exact(v) | Comparator::Greater(v) | Comparator::GreaterEq(v) | Comparator::Less(v) | Comparator::LessEq(v)) = c;
                v.is_prerelease() && v.triple() == version.triple()
            });
            if !named {
                return false;
            }
        }
        self.comparators.iter().all(|c| c.matches(version))
    }

    pub fn best<'v>(&self, available: &'v [Version]) -> Option<&'v Version> {
        available.iter().filter(|v| self.matches(v)).max()
    }
}

fn versions(list: &str) -> Vec<Version> {
    list.split_whitespace().map(|v| v.parse().unwrap_or_else(|e| panic!("{v}: {e}"))).collect()
}

fn main() {
    let mut all = versions("1.0.0 1.0.0-alpha 1.0.0-alpha.1 1.0.0-beta.11 1.0.0-beta.2 1.0.0-rc.1 0.9.12 1.10.0 1.2.0 v2.0.0+build.5 1.0.0-alpha.beta 0.0.3");
    all.sort();
    println!("sorted: {}", all.iter().map(Version::to_string).collect::<Vec<_>>().join(" < "));
    for bad in ["", "1.2", "1.2.3.4", "1.x.3", "01.2.3", "1.2.3-", "1.2.3-a..b", "1.2.3-ä", "-1.2.3", "1.2.3-01"] {
        println!("{bad:?}: {}", bad.parse::<Version>().map(|v| v.to_string()).unwrap_or_else(|e| format!("error: {e}")));
    }

    let available = versions("0.0.3 0.0.4 0.2.5 0.2.9 0.3.0 1.0.0 1.2.3 1.2.9 1.3.0 1.9.4 2.0.0-rc.1 2.0.0 2.1.0 3.0.0-beta.2");
    let requirements = ["^1.2.3", "~1.2.3", "1.2", "1", "*", ">=1.3, <2", "^0.2.5", "^0.0.3", "=1.2.3", ">1.9", "<=1.2", "2.*", "^2.0.0-rc.1", ">=3.0.0-alpha", ">=4", "1.2.3"];
    for text in requirements {
        let requirement: Requirement = text.parse().unwrap();
        let matching: Vec<String> = available.iter().filter(|v| requirement.matches(v)).map(|v| v.to_string()).collect();
        println!("{text:<14} best {:<12} of [{}]", requirement.best(&available).map_or("none".to_string(), |v| v.to_string()), matching.join(" "));
    }
    for bad in ["", "abc", "!1.2", "^1.2.3.4", ">=1.2,", "~x", "=>1.0"] {
        println!("{bad:?}: {:?}", bad.parse::<Requirement>().map(|r| r.comparators.len()));
    }

    let registry: BTreeMap<&str, Vec<Version>> = BTreeMap::from([
        ("serde-like", versions("1.0.100 1.0.188 1.0.203 2.0.0-pre.1")),
        ("rand-like", versions("0.7.3 0.8.4 0.8.5 0.9.0")),
        ("log-like", versions("0.4.17 0.4.21")),
    ]);
    let manifest = [("serde-like", "1.0.150"), ("rand-like", "0.8"), ("log-like", "~0.4.20"), ("rand-like", ">=0.9.1"), ("missing", "*")];
    for (name, requirement) in manifest {
        let chosen = registry.get(name).ok_or("unknown package").and_then(|versions| {
            let requirement: Requirement = requirement.parse().map_err(|_| "bad requirement")?;
            requirement.best(versions).ok_or("no version matches")
        });
        match chosen {
            Ok(version) => println!("{name} {requirement} -> {version}"),
            Err(why) => println!("{name} {requirement} -> {why}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        text.parse().unwrap()
    }

    fn req(text: &str) -> Requirement {
        text.parse().unwrap()
    }

    #[test]
    fn parses_and_prints() {
        for text in ["0.0.0", "1.2.3", "10.20.30-rc.1", "1.0.0-alpha.beta.3"] {
            assert_eq!(v(text).to_string(), text);
        }
        assert_eq!(v("v1.2.3+meta"), Version::new(1, 2, 3));
    }

    #[test]
    fn precedence_follows_the_specification() {
        let order = ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0"];
        for pair in order.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} should be older than {}", pair[0], pair[1]);
        }
    }

    #[test]
    fn caret_and_tilde() {
        let cases = [("^1.2.3", "1.9.0", true), ("^1.2.3", "2.0.0", false), ("^0.2.3", "0.3.0", false), ("^0.0.3", "0.0.4", false), ("~1.2.3", "1.2.99", true), ("~1.2.3", "1.3.0", false), ("~1", "1.99.0", true)];
        for (requirement, version, expected) in cases {
            assert_eq!(req(requirement).matches(&v(version)), expected, "{requirement} on {version}");
        }
    }

    #[test]
    fn prereleases_need_to_be_asked_for() {
        assert!(!req(">=1.0.0").matches(&v("2.0.0-rc.1")));
        assert!(req(">=2.0.0-alpha").matches(&v("2.0.0-rc.1")));
        assert!(!req(">=2.0.0-alpha").matches(&v("2.1.0-rc.1")));
    }

    #[test]
    fn errors_name_the_problem() {
        assert_eq!("1.2".parse::<Version>(), Err(ParseError::WrongPartCount(2)));
        assert_eq!("1.02.3".parse::<Version>().unwrap_err().to_string(), "`02` has a leading zero");
        assert!(matches!("?1".parse::<Requirement>(), Err(ParseError::BadOperator(s)) if s == "?1"));
    }

    #[test]
    fn best_of_nothing_is_none() {
        assert_eq!(req("*").best(&[]), None);
        assert_eq!(req("^5").best(&versions("1.0.0 2.0.0")), None);
    }

    #[test]
    #[should_panic(expected = "not a number")]
    fn helper_panics_on_bad_input() {
        versions("1.0.0 one.two.three");
    }
}
