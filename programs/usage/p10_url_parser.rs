#[derive(Debug)]
struct Url {
    scheme: String,
    userinfo: Option<String>,
    host: String,
    port: Option<u16>,
    path: Vec<String>,
    query: Vec<(String, String)>,
    fragment: Option<String>,
}

fn percent_decode(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err("truncated percent escape".to_string());
                }
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|e| e.to_string())?;
                let val = u8::from_str_radix(hex, 16).map_err(|_| format!("bad hex %{hex}"))?;
                out.push(val);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}

impl Url {
    fn parse(input: &str) -> Result<Self, String> {
        let (scheme, rest) = input
            .split_once("://")
            .ok_or_else(|| "missing scheme".to_string())?;
        if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-') {
            return Err(format!("invalid scheme: {scheme}"));
        }

        let (rest, fragment) = match rest.split_once('#') {
            Some((before, frag)) => (before, Some(percent_decode(frag)?)),
            None => (rest, None),
        };

        let (rest, query_str) = match rest.split_once('?') {
            Some((before, q)) => (before, Some(q)),
            None => (rest, None),
        };

        let (authority, path_str) = match rest.split_once('/') {
            Some((a, p)) => (a, p),
            None => (rest, ""),
        };

        let (userinfo, hostport) = match authority.split_once('@') {
            Some((u, hp)) => (Some(u.to_string()), hp),
            None => (None, authority),
        };

        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => {
                let port = p.parse::<u16>().map_err(|_| format!("bad port: {p}"))?;
                (h.to_ascii_lowercase(), Some(port))
            }
            None => (hostport.to_ascii_lowercase(), None),
        };

        if host.is_empty() {
            return Err("empty host".to_string());
        }

        let path: Vec<String> = path_str
            .split('/')
            .filter(|seg| !seg.is_empty())
            .map(percent_decode)
            .collect::<Result<_, _>>()?;

        let mut query = Vec::new();
        if let Some(q) = query_str {
            for pair in q.split('&').filter(|s| !s.is_empty()) {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                query.push((percent_decode(k)?, percent_decode(v)?));
            }
        }

        Ok(Self {
            scheme: scheme.to_ascii_lowercase(),
            userinfo,
            host,
            port,
            path,
            query,
            fragment,
        })
    }

    fn effective_port(&self) -> Option<u16> {
        self.port.or(match self.scheme.as_str() {
            "http" => Some(80),
            "https" => Some(443),
            "ws" => Some(80),
            "wss" => Some(443),
            _ => None,
        })
    }
}

fn main() {
    let samples = [
        "https://alice:secret@Example.COM:8443/api/v2/items%20list?q=hello+world&tag=rust%2F2024#top",
        "http://localhost/health",
        "wss://stream.example.org/feed?limit=10&sort=asc",
    ];
    for s in samples {
        let u = Url::parse(s).expect("valid url");
        println!(
            "{}://{}:{:?} user={:?} path={:?} query={:?} frag={:?}",
            u.scheme, u.host, u.effective_port(), u.userinfo, u.path, u.query, u.fragment
        );
    }
}
