use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy)]
enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Method::Get => write!(f, "GET"),
            Method::Post => write!(f, "POST"),
            Method::Put => write!(f, "PUT"),
            Method::Delete => write!(f, "DELETE"),
        }
    }
}

#[derive(Debug)]
struct HttpRequest {
    method: Method,
    host: String,
    path: String,
    query: Vec<(String, String)>,
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

impl HttpRequest {
    fn to_wire(&self) -> String {
        let mut out = String::new();
        let target = if self.query.is_empty() {
            self.path.clone()
        } else {
            let qs: Vec<String> = self.query.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{}?{}", self.path, qs.join("&"))
        };
        out.push_str(&format!("{} {} HTTP/1.1\r\n", self.method, target));
        out.push_str(&format!("Host: {}\r\n", self.host));
        for (k, v) in &self.headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(ref body) = self.body {
            out.push_str(&format!("Content-Length: {}\r\n", body.len()));
            out.push_str("\r\n");
            out.push_str(body);
        } else {
            out.push_str("\r\n");
        }
        out
    }
}

struct RequestBuilder {
    method: Method,
    host: Option<String>,
    path: String,
    query: Vec<(String, String)>,
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

impl RequestBuilder {
    fn new(method: Method) -> Self {
        Self {
            method,
            host: None,
            path: "/".to_string(),
            query: Vec::new(),
            headers: BTreeMap::new(),
            body: None,
        }
    }

    fn host(mut self, host: impl Into<String>) -> Self {
        self.host = Some(host.into());
        self
    }

    fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    fn query(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.query.push((k.into(), v.into()));
        self
    }

    fn header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into(), v.into());
        self
    }

    fn json_body(mut self, body: impl Into<String>) -> Self {
        self.headers.insert("Content-Type".into(), "application/json".into());
        self.body = Some(body.into());
        self
    }

    fn build(self) -> Result<HttpRequest, &'static str> {
        let host = self.host.ok_or("missing host")?;
        if !self.path.starts_with('/') {
            return Err("path must start with '/'");
        }
        if matches!(self.method, Method::Get) && self.body.is_some() {
            return Err("GET request should not have a body");
        }
        Ok(HttpRequest {
            method: self.method,
            host,
            path: self.path,
            query: self.query,
            headers: self.headers,
            body: self.body,
        })
    }
}

fn main() {
    let req = RequestBuilder::new(Method::Post)
        .host("api.example.com")
        .path("/v1/events")
        .query("dry_run", "false")
        .query("source", "cli")
        .header("Accept", "application/json")
        .header("X-Trace-Id", "abc-123")
        .json_body(r#"{"kind":"deploy","ok":true}"#)
        .build()
        .expect("valid req");

    println!("{}", req.to_wire().replace("\r\n", "\\r\\n\n"));

    let bad = RequestBuilder::new(Method::Get)
        .host("api.example.com")
        .json_body("{}")
        .build();
    println!("bad build: {:?}", bad.err());
}
