// Taking web addresses apart, with percent-decoding and query pairs; every way to fail has its own error.
use std::collections::BTreeMap;
use std::fmt;
use std::num::ParseIntError;
use std::str::FromStr;
use std::string::FromUtf8Error;

#[derive(Debug)]
enum UrlError {
    NoScheme,
    BadScheme(String),
    NoHost,
    BadPort(ParseIntError),
    BadEscape { at: usize, text: String },
    NotText(FromUtf8Error),
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UrlError::NoScheme => write!(f, "no `://` in the address"),
            UrlError::BadScheme(s) => write!(f, "scheme `{s}` is not known"),
            UrlError::NoHost => write!(f, "no host"),
            UrlError::BadPort(e) => write!(f, "port: {e}"),
            UrlError::BadEscape { at, text } => write!(f, "bad escape `{text}` at {at}"),
            UrlError::NotText(e) => write!(f, "escapes do not give text: {e}"),
        }
    }
}

impl std::error::Error for UrlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            UrlError::BadPort(e) => Some(e),
            UrlError::NotText(e) => Some(e),
            _ => None,
        }
    }
}

impl From<ParseIntError> for UrlError {
    fn from(e: ParseIntError) -> Self {
        UrlError::BadPort(e)
    }
}

impl From<FromUtf8Error> for UrlError {
    fn from(e: FromUtf8Error) -> Self {
        UrlError::NotText(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    Http,
    Https,
    Ftp,
}

impl Scheme {
    fn default_port(self) -> u16 {
        match self {
            Scheme::Http => 80,
            Scheme::Https => 443,
            Scheme::Ftp => 21,
        }
    }
}

impl FromStr for Scheme {
    type Err = UrlError;
    fn from_str(s: &str) -> Result<Self, UrlError> {
        match s.to_ascii_lowercase().as_str() {
            "http" => Ok(Scheme::Http),
            "https" => Ok(Scheme::Https),
            "ftp" => Ok(Scheme::Ftp),
            other => Err(UrlError::BadScheme(other.to_string())),
        }
    }
}

#[derive(Debug, PartialEq)]
struct Url {
    scheme: Scheme,
    user: Option<String>,
    host: String,
    port: Option<u16>,
    path: Vec<String>,
    query: BTreeMap<String, Vec<String>>,
    fragment: Option<String>,
}

fn decode(text: &str, plus_is_space: bool) -> Result<String, UrlError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = text.get(i + 1..i + 3).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
                let Some(hex) = hex else {
                    let end = (i + 3).min(bytes.len());
                    return Err(UrlError::BadEscape { at: i, text: String::from_utf8_lossy(&bytes[i..end]).into_owned() });
                };
                out.push(u8::from_str_radix(hex, 16)?);
                i += 3;
            }
            b'+' if plus_is_space => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    Ok(String::from_utf8(out)?)
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl FromStr for Url {
    type Err = UrlError;
    fn from_str(s: &str) -> Result<Url, UrlError> {
        let (scheme, rest) = s.split_once("://").ok_or(UrlError::NoScheme)?;
        let scheme: Scheme = scheme.parse()?;
        let (rest, fragment) = match rest.split_once('#') {
            Some((r, f)) => (r, Some(decode(f, false)?)),
            None => (rest, None),
        };
        let (rest, query_text) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path_text) = match rest.find('/') {
            Some(i) => rest.split_at(i),
            None => (rest, ""),
        };
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((u, h)) => (Some(decode(u, false)?), h),
            None => (None, authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p.parse::<u16>()?)),
            None => (host_port, None),
        };
        if host.is_empty() {
            return Err(UrlError::NoHost);
        }
        let path = path_text.split('/').filter(|p| !p.is_empty()).map(|p| decode(p, false)).collect::<Result<Vec<_>, _>>()?;
        let mut query: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for pair in query_text.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            query.entry(decode(key, true)?).or_default().push(decode(value, true)?);
        }
        Ok(Url { scheme, user, host: host.to_ascii_lowercase(), port: port.filter(|&p| p != scheme.default_port()), path, query, fragment })
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://", format!("{:?}", self.scheme).to_lowercase())?;
        if let Some(user) = &self.user {
            write!(f, "{}@", encode(user))?;
        }
        f.write_str(&self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        for piece in &self.path {
            write!(f, "/{}", encode(piece))?;
        }
        let pairs: Vec<String> = self.query.iter().flat_map(|(k, vs)| vs.iter().map(move |v| if v.is_empty() { encode(k) } else { format!("{}={}", encode(k), encode(v)) })).collect();
        if !pairs.is_empty() {
            write!(f, "?{}", pairs.join("&"))?;
        }
        if let Some(fragment) = &self.fragment {
            write!(f, "#{}", encode(fragment))?;
        }
        Ok(())
    }
}

impl Url {
    fn port(&self) -> u16 {
        self.port.unwrap_or(self.scheme.default_port())
    }
    fn first(&self, key: &str) -> Option<&str> {
        self.query.get(key)?.first().map(String::as_str)
    }
    fn number<T: FromStr>(&self, key: &str) -> Option<Result<T, T::Err>> {
        self.first(key).map(str::parse)
    }
}

fn main() {
    let inputs = [
        "https://example.org",
        "HTTP://Ann%20Lee@Example.ORG:8080/a%20b/c%2Fd/?q=rust+lang&tag=a&tag=b%26c&empty&n=42#part%202",
        "https://example.org:443/caf%C3%A9/%E6%97%A5%E6%9C%AC?x=%F0%9F%A6%80",
        "ftp://files.example.org/pub//deep///file.txt",
        "example.org/path",
        "gopher://example.org",
        "https://:80/x",
        "https://example.org:99999/",
        "https://example.org:http/",
        "https://example.org/a%2",
        "https://example.org/a%zz/b",
        "https://example.org/%ff%fe",
        "https://example.org/?k=%E6%97",
    ];
    for input in inputs {
        match input.parse::<Url>() {
            Ok(url) => {
                println!("{input}\n  = {url}");
                println!("  host {} port {} path {:?} user {:?} fragment {:?}", url.host, url.port(), url.path, url.user, url.fragment);
                if !url.query.is_empty() {
                    println!("  query {:?}", url.query);
                }
                let again: Url = url.to_string().parse().expect("its own text parses");
                assert_eq!(again, url);
            }
            Err(e) => {
                use std::error::Error;
                println!("{input}\n  error: {e}{}", e.source().map(|s| format!(" (from: {s:?})")).unwrap_or_default());
            }
        }
    }
    let url: Url = inputs[1].parse().unwrap();
    println!("{:?} {:?} {:?}", url.first("q"), url.first("tag"), url.first("none"));
    println!("{:?} {:?} {:?}", url.number::<u32>("n"), url.number::<u8>("q").map(|r| r.is_err()), url.number::<f64>("none"));
    println!("{}", encode("a b/c?d=e&f#g ü 🦀 ~._-"));
    println!("{:?}", decode("100%25+sure", true).unwrap());
}
