//! A URL parser and an HTTP request builder with validation, own error types that convert
//! into each other with `From`, and the text of the request as it would go over the wire.
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};
use std::num::ParseIntError;
use std::str::FromStr;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlError {
    MissingScheme,
    UnknownScheme(String),
    EmptyHost,
    BadPort(String, ParseIntError),
    BadEscape(usize),
    Whitespace(usize),
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UrlError::MissingScheme => write!(f, "the URL has no scheme"),
            UrlError::UnknownScheme(s) => write!(f, "scheme `{s}` is not supported"),
            UrlError::EmptyHost => write!(f, "the URL has no host"),
            UrlError::BadPort(port, _) => write!(f, "`{port}` is not a port"),
            UrlError::BadEscape(at) => write!(f, "bad percent escape at byte {at}"),
            UrlError::Whitespace(at) => write!(f, "whitespace at byte {at}"),
        }
    }
}

impl Error for UrlError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            UrlError::BadPort(_, e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scheme {
    Http,
    Https,
}

impl Scheme {
    fn default_port(self) -> u16 {
        match self {
            Scheme::Http => 80,
            Scheme::Https => 443,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    scheme: Scheme,
    host: String,
    port: Option<u16>,
    path: String,
    query: Vec<(String, String)>,
    fragment: Option<String>,
}

fn percent_decode(text: &str, offset: usize) -> Result<String, UrlError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = text.get(i + 1..i + 3).ok_or(UrlError::BadEscape(offset + i))?;
                out.push(u8::from_str_radix(hex, 16).map_err(|_| UrlError::BadEscape(offset + i))?);
                i += 2;
            }
            b'+' => out.push(b' '),
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|e| UrlError::BadEscape(offset + e.utf8_error().valid_up_to()))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => write!(out, "%{byte:02X}").unwrap(),
        }
    }
    out
}

impl FromStr for Url {
    type Err = UrlError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        if let Some(at) = input.find(char::is_whitespace) {
            return Err(UrlError::Whitespace(at));
        }
        let (scheme, rest) = input.split_once("://").ok_or(UrlError::MissingScheme)?;
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            other => return Err(UrlError::UnknownScheme(other.to_string())),
        };
        let (rest, fragment) = match rest.split_once('#') {
            Some((rest, fragment)) => (rest, Some(fragment.to_string())),
            None => (rest, None),
        };
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path) = match rest.find('/') {
            Some(slash) => rest.split_at(slash),
            None => (rest, "/"),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port.parse::<u16>().map_err(|e| UrlError::BadPort(port.to_string(), e))?)),
            None => (authority, None),
        };
        if host.is_empty() {
            return Err(UrlError::EmptyHost);
        }
        let query_offset = input.len() - query.len() - fragment.as_ref().map_or(0, |f| f.len() + 1);
        let mut pairs = Vec::new();
        let mut offset = query_offset;
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            pairs.push((percent_decode(key, offset)?, percent_decode(value, offset + key.len() + 1)?));
            offset += pair.len() + 1;
        }
        Ok(Url {
            scheme,
            host: host.to_ascii_lowercase(),
            port: port.filter(|&p| p != scheme.default_port()),
            path: path.to_string(),
            query: pairs,
            fragment,
        })
    }
}

impl Url {
    fn request_target(&self) -> String {
        let mut target = self.path.clone();
        for (i, (key, value)) in self.query.iter().enumerate() {
            target.push(if i == 0 { '?' } else { '&' });
            target += &percent_encode(key);
            if !value.is_empty() {
                target.push('=');
                target += &percent_encode(value);
            }
        }
        target
    }

    fn host_header(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scheme = if self.scheme == Scheme::Https { "https" } else { "http" };
        write!(f, "{scheme}://{}{}", self.host_header(), self.request_target())?;
        if let Some(fragment) = &self.fragment {
            write!(f, "#{fragment}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

#[derive(Debug)]
pub enum BuildError {
    Url(UrlError),
    MissingUrl,
    BodyNotAllowed(Method),
    BadHeader { name: String, problem: &'static str },
    TimeoutTooLong(Duration),
}

impl From<UrlError> for BuildError {
    fn from(e: UrlError) -> Self {
        BuildError::Url(e)
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::Url(e) => write!(f, "invalid URL: {e}"),
            BuildError::MissingUrl => f.write_str("no URL was given"),
            BuildError::BodyNotAllowed(method) => write!(f, "a {method:?} request cannot have a body"),
            BuildError::BadHeader { name, problem } => write!(f, "header {name:?}: {problem}"),
            BuildError::TimeoutTooLong(d) => write!(f, "timeout of {d:?} is too long"),
        }
    }
}

impl Error for BuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            BuildError::Url(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct Request {
    method: Method,
    url: Url,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
    timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct RequestBuilder {
    method: Method,
    url: Option<String>,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    timeout: Duration,
}

impl Request {
    pub fn builder(method: Method) -> RequestBuilder {
        RequestBuilder { method, url: None, query: vec![], headers: vec![], body: None, timeout: Duration::from_secs(30) }
    }

    pub fn get(url: &str) -> RequestBuilder {
        Self::builder(Method::Get).url(url)
    }

    pub fn to_wire(&self) -> String {
        let mut text = format!("{} {} HTTP/1.1\r\n", format!("{:?}", self.method).to_uppercase(), self.url.request_target());
        for (name, value) in &self.headers {
            let _ = write!(text, "{name}: {value}\r\n");
        }
        text.push_str("\r\n");
        text.push_str(&String::from_utf8_lossy(&self.body));
        text
    }
}

impl RequestBuilder {
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn query(mut self, key: &str, value: impl ToString) -> Self {
        self.query.push((key.to_owned(), value.to_string()));
        self
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn body(mut self, body: impl AsRef<[u8]>) -> Self {
        self.body = Some(body.as_ref().to_vec());
        self
    }

    pub fn json(self, fields: &[(&str, &dyn fmt::Debug)]) -> Self {
        let inner: Vec<String> = fields.iter().map(|(key, value)| format!("{key:?}:{value:?}")).collect();
        self.header("Content-Type", "application/json").body(format!("{{{}}}", inner.join(",")))
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn build(self) -> Result<Request, BuildError> {
        let mut url: Url = self.url.ok_or(BuildError::MissingUrl)?.parse()?;
        url.query.extend(self.query);
        if self.body.is_some() && matches!(self.method, Method::Get | Method::Delete) {
            return Err(BuildError::BodyNotAllowed(self.method));
        }
        if self.timeout > Duration::from_secs(300) {
            return Err(BuildError::TimeoutTooLong(self.timeout));
        }
        let mut headers = BTreeMap::new();
        headers.insert("Host".to_string(), url.host_header());
        headers.insert("User-Agent".to_string(), "o3-http/0.1".to_string());
        for (name, value) in self.headers {
            let bad = |problem| BuildError::BadHeader { name: name.clone(), problem };
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err(bad("the name may only have letters, digits and `-`"));
            }
            if value.contains(['\r', '\n']) {
                return Err(bad("the value must not contain a line break"));
            }
            // Header names are written in the usual Title-Case; a later value replaces an earlier one.
            let canonical: Vec<String> = name
                .split('-')
                .map(|part| {
                    let mut chars = part.chars();
                    chars.next().map_or(String::new(), |first| first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase())
                })
                .collect();
            headers.insert(canonical.join("-"), value);
        }
        let body = self.body.unwrap_or_default();
        if !body.is_empty() || matches!(self.method, Method::Post | Method::Put) {
            headers.insert("Content-Length".into(), body.len().to_string());
        }
        Ok(Request { method: self.method, url, headers, body, timeout: self.timeout })
    }
}

fn show(result: Result<Request, BuildError>) {
    match result {
        Ok(request) => {
            println!("{:?} {} (timeout {:?})", request.method, request.url, request.timeout);
            for line in request.to_wire().split("\r\n") {
                println!("  | {line}");
            }
        }
        Err(e) => {
            let mut message = format!("error: {e}");
            let mut source = e.source();
            while let Some(inner) = source {
                message += &format!(" <- {inner}");
                source = inner.source();
            }
            println!("{message}");
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let url: Url = "HTTPS://Example.org:8443/a/b%20c?q=rust+lang&page=2&flag&name=J%C3%BCrgen#top".parse()?;
    println!("{url:#?}");
    println!("{url}");
    for text in ["http://localhost", "http://localhost:80/x", "https://h:443", "http://h:8080?x=1"] {
        let url: Url = text.parse()?;
        println!("{text} -> {url} (target {:?}, host {:?})", url.request_target(), url.host_header());
    }
    for bad in ["example.org/x", "ftp://files.example.org", "http://:80/", "http://h:99999/", "http://h/?a=%zz", "http://h/?a=%C3", "http://h/a b", "http://h/?a=1&b=%4"] {
        match bad.parse::<Url>() {
            Ok(url) => println!("{bad:?} parsed as {url}"),
            Err(e) => println!("{bad:?}: {e} / {e:?}"),
        }
    }

    show(Request::get("http://api.example.org/v1/items").query("limit", 20).query("filter", "price<10 & new").header("accept", "application/json").build());
    let base = Request::builder(Method::Post).url("https://api.example.org/v1/items").header("x-request-id", "abc-123").timeout(Duration::from_millis(2500));
    show(base.clone().json(&[("name", &"Widget \"XL\""), ("price", &12.5), ("tags", &["a", "b"]), ("stock", &None::<u32>)]).build());
    show(base.clone().header("X-REQUEST-ID", "second wins").body("").build());
    show(Request::builder(Method::Delete).url("http://h/items/7").build());
    show(Request::get("http://h/").body("not allowed").build());
    show(Request::builder(Method::Put).build());
    show(Request::get("https://h:x/").build());
    show(base.clone().header("Bad Header", "v").build());
    show(base.clone().header("X-Trace", "a\r\nInjected: yes").build());
    show(base.timeout(Duration::from_secs(3600)).build());
    let request = Request::get("gopher://old.example.org").build()?;
    println!("not reached: {request:?}");
    Ok(())
}
