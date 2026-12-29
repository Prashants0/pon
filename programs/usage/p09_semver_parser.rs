use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<String>,
}

impl FromStr for SemVer {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.split('+').next().unwrap_or(s);
        let (core, pre_str) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("invalid version: {s}"));
        }
        let major = parts[0].parse().map_err(|_| format!("bad major: {s}"))?;
        let minor = parts[1].parse().map_err(|_| format!("bad minor: {s}"))?;
        let patch = parts[2].parse().map_err(|_| format!("bad patch: {s}"))?;
        let pre = match pre_str {
            Some(p) if !p.is_empty() => p.split('.').map(String::from).collect(),
            Some(_) => return Err(format!("empty prerelease: {s}")),
            None => Vec::new(),
        };
        Ok(Self { major, minor, patch, pre })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                        let ord = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

fn matches_req(v: &SemVer, req: &str) -> bool {
    if let Some(rest) = req.strip_prefix('^') {
        let base: SemVer = rest.parse().unwrap();
        let upper = if base.major > 0 {
            SemVer { major: base.major + 1, minor: 0, patch: 0, pre: vec![] }
        } else if base.minor > 0 {
            SemVer { major: 0, minor: base.minor + 1, patch: 0, pre: vec![] }
        } else {
            SemVer { major: 0, minor: 0, patch: base.patch + 1, pre: vec![] }
        };
        v >= &base && v < &upper
    } else if let Some(rest) = req.strip_prefix('~') {
        let base: SemVer = rest.parse().unwrap();
        let upper = SemVer { major: base.major, minor: base.minor + 1, patch: 0, pre: vec![] };
        v >= &base && v < &upper
    } else if let Some(rest) = req.strip_prefix(">=") {
        let base: SemVer = rest.parse().unwrap();
        v >= &base
    } else {
        let base: SemVer = req.parse().unwrap();
        v == &base
    }
}

fn main() {
    let raw = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0",
        "1.2.3+build.42",
        "2.0.0",
        "0.2.3",
        "0.2.9",
    ];
    let mut versions: Vec<SemVer> = raw.iter().map(|s| s.parse().unwrap()).collect();
    versions.sort();
    for v in &versions {
        println!("{v}");
    }
    for req in ["^1.0.0", "~1.2.0", "^0.2.3", ">=1.0.0-beta.2"] {
        let matched: Vec<String> = versions
            .iter()
            .filter(|v| matches_req(v, req))
            .map(|v| v.to_string())
            .collect();
        println!("req {req} => [{}]", matched.join(", "));
    }
}
