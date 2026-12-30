use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io::{self, BufRead, BufWriter, Cursor, Write};
use std::net::Ipv4Addr;
use std::ops::ControlFlow;
use std::str::FromStr;

const LOG: &str = r#"
10.0.0.1 - - [10/Oct/2023:13:55:36] "GET /index.html HTTP/1.1" 200 2326 0.012
10.0.0.2 - bob [10/Oct/2023:13:55:40] "POST /api/items HTTP/1.1" 201 57 0.230
192.168.1.77 - - [10/Oct/2023:13:56:01] "GET /missing HTTP/1.0" 404 - 0.003
10.0.0.1 - - [10/Oct/2023:13:57:12] "GET /index.html?q=a%20b HTTP/1.1" 304 0 0.001
garbage line
10.0.0.999 - - [10/Oct/2023:13:57:12] "GET / HTTP/1.1" 200 1 0.1
10.0.0.2 - bob [10/Oct/2023:14:02:59] "DELETE /api/items/7 HTTP/1.1" 500 12 1.5
10.0.0.3 - "eve" [10/Oct/2023:14:03:00] "BREW /pot HTTP/1.1" 418 9 0.5
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Method { Get, Post, Delete }
impl FromStr for Method { type Err = String; fn from_str(s: &str) -> Result<Self, String> { Ok(match s { "GET" => Self::Get, "POST" => Self::Post, "DELETE" => Self::Delete, _ => return Err(format!("unknown method {s}")) }) } }

#[derive(Debug, Clone)]
struct Hit<'a> { ip: Ipv4Addr, user: Option<&'a str>, minute: (u8, u8), method: Method, path: &'a str, query: Vec<(&'a str, String)>, status: u16, bytes: Option<u64>, secs: f32 }

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() + 0 && s.is_char_boundary(i + 3) => match u8::from_str_radix(&s[i + 1..i + 3], 16) { Ok(x) => { out.push(x); i += 2 } Err(_) => out.push(b'%') },
            b'+' => out.push(b' '),
            x => out.push(x),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn parse(line: &str) -> Result<Hit<'_>, Box<dyn std::error::Error>> {
    let (ip, rest) = line.split_once(' ').ok_or("no fields")?;
    let (who, rest) = rest.split_once('[').ok_or("no time")?;
    let (time, rest) = rest.split_once("] \"").ok_or("no request")?;
    let (request, rest) = rest.split_once("\" ").ok_or_else(|| format!("no end in {:?}", &rest[..rest.len().min(12)]))?;
    let user = who.trim().rsplit(' ').next().filter(|u| *u != "-").map(|u| u.trim_matches('"'));
    let mut req = request.split(' ');
    let (method, target) = (req.next().unwrap_or_default().parse()?, req.next().ok_or("no path")?);
    let (path, query) = target.split_once('?').map_or((target, vec![]), |(p, q)| (p, q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k, unescape(v))).collect()));
    let mut time = time.rsplitn(4, ':');
    let _sec = time.next();
    let minute = time.next().zip(time.next()).ok_or("bad time")?;
    let [status, bytes, secs] = <[&str; 3]>::try_from(rest.split_whitespace().collect::<Vec<_>>()).map_err(|v| format!("{} numbers", v.len()))?;
    Ok(Hit { ip: ip.parse()?, user, minute: (minute.1.parse()?, minute.0.parse()?), method, path, query, status: status.parse()?, bytes: match bytes { "-" => None, b => Some(b.parse()?) }, secs: secs.parse()? })
}
struct Table<W: Write> { out: W, widths: Vec<usize> }
impl<W: Write> Table<W> {
    fn row<const N: usize>(&mut self, cells: [&dyn fmt::Display; N]) -> io::Result<()> {
        for (i, c) in cells.iter().enumerate() { let w = self.widths.get(i).copied().unwrap_or(0); let s = c.to_string(); if i > 0 { self.out.write_all(b"  ")? } write!(self.out, "{s:<w$}")?; }
        self.out.write_all(b"\n")
    }
}
fn class(status: u16) -> &'static str { match status / 100 { 2 => "ok", 3 => "moved", 4 => "client", 5 => "server", _ => "?" } }

fn main() -> io::Result<()> {
    let lines: Vec<String> = Cursor::new(LOG).lines().collect::<io::Result<_>>()?;
    let (good, bad): (Vec<_>, Vec<_>) = lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(i, l)| parse(l).map_err(|e| (i, e.to_string()))).partition(Result::is_ok);
    let hits: Vec<Hit> = good.into_iter().map(Result::unwrap).collect();
    for (line, why) in bad.into_iter().filter_map(Result::err) { println!("line {line}: {why}"); }
    let mut buf = Vec::new();
    {
        let mut t = Table { out: BufWriter::new(&mut buf), widths: vec![14, 7, 14, 3] };
        t.row([&"address", &"method", &"path", &"status"])?;
        for h in &hits { t.row([&h.ip, &format_args!("{:?}", h.method), &h.path, &h.status, &class(h.status)])?; }
        t.out.flush()?;
    }
    print!("{}", String::from_utf8(buf).expect("text"));
    let mut by_ip: BTreeMap<Ipv4Addr, (u32, u64, f32)> = BTreeMap::new();
    for Hit { ip, bytes, secs, .. } in &hits { let e = by_ip.entry(*ip).or_default(); e.0 += 1; e.1 += bytes.unwrap_or(0); e.2 = e.2.max(*secs); }
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for (ip, (n, b, s)) in &by_ip { writeln!(out, "{:<15} {n} {b:>6} {s:.3} {}", ip.to_string(), ip.is_private())?; }
    let minutes = hits.iter().map(|h| h.minute).collect::<std::collections::BTreeSet<_>>();
    writeln!(out, "{minutes:?} {:?}", minutes.range((14, 0)..).next())?;
    let status: HashMap<&str, Vec<u16>> = hits.iter().fold(HashMap::new(), |mut m, h| { m.entry(class(h.status)).or_insert_with(Vec::new).push(h.status); m });
    let mut keys: Vec<_> = status.iter().collect(); keys.sort_by_key(|(k, v)| (std::cmp::Reverse(v.len()), **k));
    writeln!(out, "{keys:?}")?;
    writeln!(out, "{:?}", hits.iter().find(|h| !h.query.is_empty()).map(|h| (&h.query, h.user)))?;
    let budget = hits.iter().try_fold(0.0f32, |t, h| if t + h.secs > 1.0 { ControlFlow::Break((t, h.path)) } else { ControlFlow::Continue(t + h.secs) });
    writeln!(out, "{budget:?} {}", unescape("caf%C3%A9+%zz%"))?;
    let (slow, _) = hits.iter().map(|h| (h.path, h.secs)).reduce(|a, b| if b.1 > a.1 { b } else { a }).unwrap();
    writeln!(out, "slowest {slow}; users {:?}", hits.iter().filter_map(|h| h.user).collect::<Vec<_>>())
}
