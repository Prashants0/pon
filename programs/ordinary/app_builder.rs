//! The builder pattern: requests, with validation and a typed-state builder.
use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::marker::PhantomData;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Method { #[default] Get, Post, Delete }
impl AsRef<str> for Method { fn as_ref(&self) -> &str { match self { Method::Get => "GET", Method::Post => "POST", Method::Delete => "DELETE" } } }

#[derive(Debug, Clone, PartialEq)]
pub struct Request { method: Method, url: String, headers: BTreeMap<String, String>, query: Vec<(String, String)>, body: Option<Vec<u8>>, timeout: Duration, retries: u8 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError { MissingUrl, BadScheme(String), BodyNotAllowed(Method), TooManyRetries { max: u8, got: u8 } }
impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use BuildError::*;
        match self {
            MissingUrl => f.pad("no url was given"),
            BadScheme(s) => write!(f, "scheme {s:?} is not supported"),
            BodyNotAllowed(m) => write!(f, "{} takes no body", m.as_ref()),
            TooManyRetries { max, got } => write!(f, "{got} retries, at most {max}"),
        }
    }
}
impl std::error::Error for BuildError {}

#[must_use]
#[derive(Debug, Default, Clone)]
pub struct RequestBuilder { method: Method, url: Option<String>, headers: BTreeMap<String, String>, query: Vec<(String, String)>, body: Option<Vec<u8>>, timeout: Option<Duration>, retries: u8 }

impl Request {
    pub const MAX_RETRIES: u8 = 5;
    pub fn builder() -> RequestBuilder { RequestBuilder::default() }
    pub fn get(url: impl Into<String>) -> RequestBuilder { Self::builder().url(url) }
}
impl RequestBuilder {
    pub fn method(mut self, m: Method) -> Self { self.method = m; self }
    pub fn url(mut self, url: impl Into<String>) -> Self { self.url = Some(url.into()); self }
    pub fn header<K: AsRef<str>, V: ToString>(mut self, k: K, v: V) -> Self { self.headers.insert(k.as_ref().to_ascii_lowercase(), v.to_string()); self }
    pub fn query<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(mut self, pairs: I) -> Self { self.query.extend(pairs.into_iter().map(|(a, b)| (a.to_owned(), b.to_owned()))); self }
    pub fn body<B: Into<Vec<u8>>>(mut self, b: B) -> Self { self.body = Some(b.into()); self }
    pub fn timeout(self, d: Duration) -> Self { Self { timeout: Some(d), ..self } }
    pub fn retries(mut self, n: u8) -> Self { self.retries = n; self }
    pub fn when(self, yes: bool, f: impl FnOnce(Self) -> Self) -> Self { if yes { f(self) } else { self } }
    pub fn build(self) -> Result<Request, BuildError> {
        let url = self.url.filter(|u| !u.is_empty()).ok_or(BuildError::MissingUrl)?;
        match url.split_once("://") {
            Some(("http" | "https", _)) => {}
            Some((other, _)) => return Err(BuildError::BadScheme(other.to_string())),
            None => return Err(BuildError::BadScheme(String::new())),
        }
        if self.body.is_some() && self.method != Method::Post { return Err(BuildError::BodyNotAllowed(self.method)) }
        if self.retries > Request::MAX_RETRIES { return Err(BuildError::TooManyRetries { max: Request::MAX_RETRIES, got: self.retries }) }
        let mut headers = self.headers;
        if let Some(b) = &self.body { headers.entry("content-length".into()).or_insert_with(|| b.len().to_string()); }
        Ok(Request { method: self.method, url, headers, query: self.query, body: self.body, timeout: self.timeout.unwrap_or(Duration::from_secs(30)), retries: self.retries })
    }
}
impl fmt::Display for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method.as_ref(), self.url)?;
        for (i, (k, v)) in self.query.iter().enumerate() { write!(f, "{}{k}={v}", if i == 0 { '?' } else { '&' })?; }
        f.write_char('\n')?;
        for (k, v) in &self.headers { writeln!(f, "{k}: {v}")?; }
        if let Some(b) = &self.body { writeln!(f, "\n{}", String::from_utf8_lossy(b))?; }
        Ok(())
    }
}

pub struct NoName;
pub struct HasName;
pub struct UserBuilder<S> { name: String, age: Option<u8>, state: PhantomData<S> }
#[derive(Debug)]
pub struct User { pub name: String, pub age: Option<u8> }
impl UserBuilder<NoName> {
    pub const fn new() -> Self { UserBuilder { name: String::new(), age: None, state: PhantomData } }
    pub fn name(self, name: &str) -> UserBuilder<HasName> { UserBuilder { name: name.into(), age: self.age, state: PhantomData } }
}
impl<S> UserBuilder<S> { pub fn age(self, age: u8) -> Self { UserBuilder { age: Some(age), ..self } } }
impl UserBuilder<HasName> { pub fn build(self) -> User { User { name: self.name, age: self.age } } }

fn main() -> Result<(), BuildError> {
    let r = Request::get("https://example.org/find").query([("q", "tovi"), ("page", "2")]).header("Accept", "text/html").header("X-Depth", 3).timeout(Duration::from_millis(1500)).build()?;
    print!("{r}");
    println!("{r:#?}");
    let post = Request::builder().url(String::from("http://localhost:80/")).method(Method::Post).body("{\"a\":1}").when(true, |b| b.header("x-extra", true)).when(false, |b| b.retries(200));
    print!("{}", post.clone().build()?);
    let bad = [Request::builder(), Request::get("ftp://x"), Request::get("nothing"), Request::get("http://x").body(vec![1, 2]), post.retries(9)];
    for b in bad { if let Err(e) = b.build() { println!("{e:<30}|"); } }
    println!("{:?}", UserBuilder::new().age(30).name("Mia").build());
    Ok(())
}
