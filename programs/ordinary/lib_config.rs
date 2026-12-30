use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fmt::{self, Display};
use std::num::{IntErrorKind, ParseFloatError, ParseIntError};
use std::process::ExitCode;
use std::str::{FromStr, ParseBoolError};
use std::time::Duration;

#[derive(Debug, Default, Clone, PartialEq)]
struct Ini { sections: BTreeMap<String, BTreeMap<String, String>> }
#[derive(Debug)]
enum ConfigError { Line { no: usize, text: String }, Missing { section: &'static str, key: String }, Value { key: String, source: Box<dyn Error + Send + Sync> }, Cycle(Vec<String>) }
impl Display for ConfigError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self { Self::Line { no, text } => write!(f, "line {no}: cannot read {text:?}"), Self::Missing { section, key } => write!(f, "[{section}] needs `{key}`"), Self::Value { key, .. } => write!(f, "bad value of `{key}`"), Self::Cycle(k) => write!(f, "{} needs itself", k.join(" -> ")) } } }
impl Error for ConfigError { fn source(&self) -> Option<&(dyn Error + 'static)> { match self { ConfigError::Value { source, .. } => Some(source.as_ref()), _ => None } } }
trait Setting: Sized { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>>; }
macro_rules! settings { ($($t:ty => $e:ty),+ $(,)?) => { $(impl Setting for $t { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> { s.parse::<$t>().map_err(|e: $e| e.into()) } })+ } }
settings!(u16 => ParseIntError, i32 => ParseIntError, f64 => ParseFloatError, bool => ParseBoolError);
impl Setting for String { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> { Ok(s.trim_matches('"').replace("\\n", "\n")) } }
impl Setting for Duration { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> { let at = s.find(|c: char| !c.is_ascii_digit()).ok_or("no unit")?; let n: u64 = s[..at].parse()?; Ok(match s[at..].trim() { "ms" => Duration::from_millis(n), "s" => Duration::from_secs(n), "min" => Duration::from_secs(n.checked_mul(60).ok_or("too long")?), u => return Err(format!("unknown unit {u:?}").into()) }) } }
impl<T: Setting> Setting for Vec<T> { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> { s.split(',').map(str::trim).filter(|p| !p.is_empty()).map(T::read).collect() } }
impl<T: Setting> Setting for Option<T> { fn read(s: &str) -> Result<Self, Box<dyn Error + Send + Sync>> { if s == "none" { Ok(None) } else { T::read(s).map(Some) } } }
impl FromStr for Ini {
    type Err = ConfigError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (mut ini, mut section) = (Ini::default(), String::new());
        for (no, line) in s.lines().map(|l| l.split_once([';', '#']).map_or(l, |p| p.0).trim()).enumerate().map(|(i, l)| (i + 1, l)).filter(|(_, l)| !l.is_empty()) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { section.clear(); section.push_str(name.trim()); ini.sections.entry(section.clone()).or_default(); }
            else if let Some((k, v)) = line.split_once('=').map(|(k, v)| (k.trim_end(), v.trim_start())).filter(|(k, _)| !k.is_empty() && !k.contains(char::is_whitespace)) { ini.sections.entry(section.clone()).or_default().insert(k.to_ascii_lowercase(), v.to_owned()); }
            else { return Err(ConfigError::Line { no, text: line.chars().take(20).collect() }) }
        }
        Ok(ini)
    }
}
impl Ini {
    fn raw(&self, section: &str, key: &str) -> Option<&str> { self.sections.get(section)?.get(key).map(|s| s.as_str()) }
    fn expand(&self, section: &str, key: &str, seen: &mut Vec<String>) -> Result<Option<String>, ConfigError> {
        let Some(mut rest) = self.raw(section, key) else { return Ok(None) };
        if seen.iter().any(|k| k == key) { seen.push(key.to_string()); return Err(ConfigError::Cycle(std::mem::take(seen))) }
        seen.push(key.to_string());
        let mut out = String::with_capacity(rest.len());
        while let Some((before, after)) = rest.split_once("${") { out += before; let (name, after) = after.split_once('}').unwrap_or((after, "")); match self.expand(section, name, seen)? { Some(v) => out += &v, None => out.push_str(&env::var(name).unwrap_or_default()) } rest = after; }
        seen.pop();
        Ok(Some(out + rest))
    }
    fn get<T: Setting>(&self, section: &'static str, key: &str) -> Result<T, ConfigError> { self.get_or_else(section, key, || Err(ConfigError::Missing { section, key: key.to_string() })) }
    fn get_or<T: Setting>(&self, section: &'static str, key: &str, or: T) -> Result<T, ConfigError> { self.get_or_else(section, key, move || Ok(or)) }
    fn get_or_else<T: Setting>(&self, section: &'static str, key: &str, or: impl FnOnce() -> Result<T, ConfigError>) -> Result<T, ConfigError> { match self.expand(section, key, &mut vec![])? { Some(v) => T::read(&v).map_err(|source| ConfigError::Value { key: key.into(), source }), None => or() } }
}
impl Display for Ini { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, (name, keys)) in self.sections.iter().enumerate() { if i > 0 { writeln!(f)? } if !name.is_empty() { writeln!(f, "[{name}]")? } let w = keys.keys().map(String::len).max().unwrap_or(0); keys.iter().try_for_each(|(k, v)| writeln!(f, "{k:w$} = {v}"))? } Ok(()) } }
#[derive(Debug, Clone, PartialEq)]
struct Server { host: String, port: u16, timeout: Duration, ratio: f64, debug: bool, ports: Vec<u16>, limit: Option<i32>, greeting: String }
impl TryFrom<&Ini> for Server { type Error = ConfigError; fn try_from(i: &Ini) -> Result<Self, ConfigError> { const S: &str = "server"; Ok(Server { host: i.get(S, "host")?, port: i.get_or(S, "port", 80)?, timeout: i.get_or(S, "timeout", Duration::from_secs(30))?, ratio: i.get(S, "ratio")?, debug: i.get_or(S, "debug", false)?, ports: i.get(S, "ports")?, limit: i.get_or(S, "limit", None)?, greeting: i.get_or(S, "greeting", String::new())? }) } }
fn chain(e: &(dyn Error + 'static)) -> String { let mut out = e.to_string(); let mut at = e.source(); while let Some(e) = at { out += &format!(": {e}"); at = e.source(); } out }

fn main() -> ExitCode {
    let text = "; settings\nname = demo\n[server]\nHost = \"${prefix}.example.org\" # where\nprefix=www\nport = 8080\ntimeout = 1500ms\nratio=.75\nports = 1, 2,3,\nlimit = none\ngreeting = Hi\\n${name_that_is_not_set_1}!\n\n[ paths ]\nroot=/srv\n";
    let mut ini: Ini = match text.parse() { Ok(i) => i, Err(e) => { eprintln!("{e}"); return ExitCode::FAILURE } };
    println!("{ini}"); println!("{:#?}", Server::try_from(&ini).unwrap()); println!("{}", ini.to_string().parse::<Ini>().is_ok_and(|i| i == ini));
    for (k, v) in [("port", "70000"), ("port", "-1"), ("ratio", "x"), ("debug", "yes"), ("timeout", "5 parsecs"), ("timeout", "5"), ("timeout", "99999999999999999999s"), ("ports", "1,b"), ("host", "${prefix}"), ("prefix", "${host}")] {
        let s = ini.sections.get_mut("server").unwrap(); let old = s.insert(k.into(), v.into());
        match Server::try_from(&ini) { Ok(s) => println!("{k}={v} ok {:?}", s.host), Err(e) => { print!("{k}={v} {}", chain(&e)); if let ConfigError::Value { source, .. } = &e { if let Some(p) = source.downcast_ref::<ParseIntError>() { print!(" ({})", matches!(p.kind(), IntErrorKind::PosOverflow | IntErrorKind::NegOverflow)) } } println!() } }
        if k != "host" { ini.sections.entry("server".into()).and_modify(|s| { if let Some(o) = old { s.insert(k.to_string(), o); } else { s.remove(k); } }); }
    }
    ini.sections.remove("server"); println!("{}", Server::try_from(&ini).unwrap_err()); println!("{}", "[a]\nno value here at all, really".parse::<Ini>().unwrap_err());
    let args: Vec<String> = env::args().skip(1).collect(); if args.is_empty() { ExitCode::from(3) } else { ExitCode::SUCCESS }
}
