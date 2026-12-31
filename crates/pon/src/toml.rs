//! Reads TOML 1.1, as far as `Cargo.toml` and `Cargo.lock` need it: everything but the values of dates, which stay text.
//! Each key and value knows where it stands, so an error can show it.
use std::fmt;

pub type At = (u32, u32);
#[derive(Debug, PartialEq)]
pub struct Wrong { pub at: At, pub message: String }
type Res<T> = Result<T, Wrong>;
fn wrong<T>(at: At, message: impl Into<String>) -> Res<T> { Err(Wrong { at, message: message.into() }) }

#[derive(Clone, Debug, PartialEq)]
pub enum Value { Text(String), Whole(i64), Broken(f64), Bool(bool), Date(String), List(Vec<Item>), Table(Table) }
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub at: At, pub value: Value }
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub key: String, pub key_at: At, pub item: Item }
/// The entries in the order of the file.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Table { pub entries: Vec<Entry>, how: How }
/// What may still be added to a table, which depends on how it was written.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum How {
    /// Only named on the way to another one: `[a.b]` makes such an `a`, and `[a]` may still come.
    #[default]
    Passed,
    /// `[a]`.
    Header,
    /// `a.b = 1` makes such an `a`, to which only keys of the same table can add.
    Dotted,
    /// `{ .. }` is complete.
    Inline,
}

impl fmt::Display for Value {
    /// Its kind, for an error.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self { Value::Text(_) => "a string", Value::Whole(_) | Value::Broken(_) => "a number", Value::Bool(_) => "a boolean", Value::Date(_) => "a date", Value::List(_) => "an array", Value::Table(_) => "a table" })
    }
}
impl Table {
    pub fn get(&self, key: &str) -> Option<&Item> { self.entries.iter().find(|e| e.key == key).map(|e| &e.item) }
    fn place(&mut self, key: &Key, new: impl FnOnce() -> Value) -> &mut Entry {
        let i = self.entries.iter().position(|e| e.key == key.0).unwrap_or_else(|| {
            self.entries.push(Entry { key: key.0.clone(), key_at: key.1, item: Item { at: key.1, value: new() } });
            self.entries.len() - 1
        });
        &mut self.entries[i]
    }
}

type Key = (String, At);
struct Reader<'a> { src: &'a str, at: usize }

pub fn read(src: &str) -> Res<Table> {
    let mut r = Reader { src, at: if src.starts_with('\u{feff}') { 3 } else { 0 } };
    let mut root = Table { how: How::Header, ..Table::default() };
    // The table that keys belong to now, by the way to it.
    let mut now: Vec<Key> = vec![];
    loop {
        r.blank()?;
        let from = r.at;
        match r.peek() {
            None => return Ok(root),
            Some(b'[') => {
                r.at += 1;
                let many = r.eat(b'[');
                r.space();
                now = r.key()?;
                if !r.eat(b']') || many && !r.eat(b']') { return wrong(r.here(), if many { "`]]` is missing" } else { "`]` is missing" }) }
                let at = (from as u32, r.at as u32);
                r.line_end()?;
                header(&mut root, &now, many, at)?;
            }
            Some(_) => {
                let (key, item) = r.pair()?;
                r.line_end()?;
                set(find(&mut root, &now), key, item)?;
            }
        }
    }
}
/// The table that this way leads to, which `header` has made.
fn find<'t>(root: &'t mut Table, way: &[Key]) -> &'t mut Table {
    let mut t = root;
    for k in way { t = inner(&mut t.place(k, || Value::Table(Table::default())).item.value).expect("made by its header") }
    t
}
/// The table itself, or the last one of an array of them.
fn inner(v: &mut Value) -> Option<&mut Table> {
    match v {
        Value::Table(t) => Some(t),
        Value::List(l) => match &mut l.last_mut()?.value { Value::Table(t) => Some(t), _ => None },
        _ => None,
    }
}
fn twice(k: &Key) -> Wrong { Wrong { at: k.1, message: format!("the key `{}` is there twice", k.0) } }
fn header(root: &mut Table, way: &[Key], many: bool, at: At) -> Res<()> {
    let (last, before) = way.split_last().expect("a key has a part");
    let mut t = root;
    for k in before {
        let e = t.place(k, || Value::Table(Table::default()));
        // One in brackets or braces is a value, and complete.
        if matches!(&e.item.value, Value::List(l) if !is_open(l)) { return Err(twice(k)) }
        t = match inner(&mut e.item.value) { Some(t) if t.how != How::Inline => t, _ => return Err(twice(k)) };
    }
    if many {
        let e = t.place(last, || Value::List(vec![]));
        let Value::List(l) = &mut e.item.value else { return Err(twice(last)) };
        if !l.is_empty() && !is_open(l) || l.is_empty() && e.key_at != last.1 { return Err(twice(last)) }
        l.push(Item { at, value: Value::Table(Table { how: How::Header, ..Table::default() }) });
        return Ok(());
    }
    let e = t.place(last, || Value::Table(Table::default()));
    match &mut e.item.value { Value::Table(t) if t.how == How::Passed => t.how = How::Header, _ => return Err(twice(last)) }
    e.item.at = at;
    Ok(())
}
/// Was it written with `[[..]]`?
fn is_open(l: &[Item]) -> bool { matches!(l.last(), Some(Item { value: Value::Table(t), .. }) if t.how == How::Header) }
fn set(table: &mut Table, key: Vec<Key>, item: Item) -> Res<()> {
    let (last, before) = key.split_last().expect("a key has a part");
    let mut t = table;
    for k in before {
        let e = t.place(k, || Value::Table(Table { how: How::Dotted, ..Table::default() }));
        t = match &mut e.item.value { Value::Table(t) if t.how == How::Dotted => t, _ => return Err(twice(k)) };
    }
    if t.get(&last.0).is_some() { return Err(twice(last)) }
    t.entries.push(Entry { key: last.0.clone(), key_at: last.1, item });
    Ok(())
}

fn is_bare(c: u8) -> bool { c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_') }
impl Reader<'_> {
    fn peek(&self) -> Option<u8> { self.src.as_bytes().get(self.at).copied() }
    fn rest(&self) -> &str { &self.src[self.at..] }
    fn here(&self) -> At { (self.at as u32, self.at as u32 + self.rest().chars().next().filter(|c| *c != '\n').map_or(0, |c| c.len_utf8() as u32)) }
    fn eat(&mut self, c: u8) -> bool { let is = self.peek() == Some(c); self.at += is as usize; is }
    fn space(&mut self) { while matches!(self.peek(), Some(b' ' | b'\t')) { self.at += 1 } }
    /// A line ends with `\n` or `\r\n`.
    fn new_line(&mut self) -> bool {
        let n = if self.rest().starts_with("\r\n") { 2 } else { self.rest().starts_with('\n') as usize };
        self.at += n;
        n > 0
    }
    fn comment(&mut self) -> Res<()> {
        self.space();
        if self.peek() != Some(b'#') { return Ok(()) }
        let end = self.rest().find('\n').map_or(self.src.len(), |i| self.at + i);
        let end = if self.src[self.at..end].ends_with('\r') && end < self.src.len() { end - 1 } else { end };
        if let Some(i) = self.src[self.at..end].find(is_control) { self.at += i; return wrong(self.here(), "a control character is not allowed in a comment") }
        self.at = end;
        Ok(())
    }
    /// Go over empty lines and comments.
    fn blank(&mut self) -> Res<()> { loop { self.comment()?; if !self.new_line() { return Ok(()) } } }
    fn line_end(&mut self) -> Res<()> {
        self.comment()?;
        if self.peek().is_none() || self.new_line() { Ok(()) } else { wrong(self.here(), "the line should end here") }
    }
    /// `a."b".c`, and the space after it.
    fn key(&mut self) -> Res<Vec<Key>> {
        let mut all = vec![];
        loop {
            self.space();
            let from = self.at;
            let part = match self.peek() {
                Some(q @ (b'"' | b'\'')) => {
                    if self.rest().as_bytes().starts_with(&[q; 3]) { return wrong(self.here(), "a key cannot be a string of several lines") }
                    self.text(q)?
                }
                Some(c) if is_bare(c) => { while self.peek().is_some_and(is_bare) { self.at += 1 } self.src[from..self.at].into() }
                _ => return wrong(self.here(), "here should be a key"),
            };
            all.push((part, (from as u32, self.at as u32)));
            self.space();
            if !self.eat(b'.') { return Ok(all) }
        }
    }
    fn pair(&mut self) -> Res<(Vec<Key>, Item)> {
        let key = self.key()?;
        if !self.eat(b'=') { return wrong(self.here(), "`=` is missing after the key") }
        self.space();
        Ok((key, self.value(0)?))
    }
    fn value(&mut self, deep: u32) -> Res<Item> {
        let from = self.at;
        if deep > 80 { return wrong(self.here(), "this is nested too deeply") }
        let value = match self.peek() {
            Some(q @ (b'"' | b'\'')) => Value::Text(if self.rest().as_bytes().starts_with(&[q; 3]) { self.long_text(q)? } else { self.text(q)? }),
            Some(b'[') => {
                self.at += 1;
                let mut l = vec![];
                loop {
                    self.blank()?;
                    if self.eat(b']') { break }
                    l.push(self.value(deep + 1)?);
                    self.blank()?;
                    if self.eat(b',') { continue }
                    if self.eat(b']') { break }
                    return wrong(self.here(), "`,` or `]` is missing");
                }
                Value::List(l)
            }
            Some(b'{') => {
                self.at += 1;
                let mut t = Table { how: How::Inline, ..Table::default() };
                loop {
                    self.blank()?;
                    if self.eat(b'}') { break }
                    let key = self.key()?;
                    if !self.eat(b'=') { return wrong(self.here(), "`=` is missing after the key") }
                    self.space();
                    let item = self.value(deep + 1)?;
                    set(&mut t, key, item)?;
                    self.blank()?;
                    if self.eat(b',') { continue }
                    if self.eat(b'}') { break }
                    return wrong(self.here(), "`,` or `}` is missing");
                }
                Value::Table(t)
            }
            _ => self.plain()?,
        };
        Ok(Item { at: (from as u32, self.at as u32), value })
    }
    /// A boolean, a number or a date.
    fn plain(&mut self) -> Res<Value> {
        let from = self.at;
        let word = |r: &mut Self| while r.peek().is_some_and(|c| is_bare(c) || matches!(c, b'+' | b'.' | b':')) { r.at += 1 };
        word(self);
        let is_day = |s: &str| s.len() == 10 && s.bytes().enumerate().all(|(i, c)| if matches!(i, 4 | 7) { c == b'-' } else { c.is_ascii_digit() });
        // Between a day and a time can be a space.
        if is_day(&self.src[from..self.at]) && self.rest().as_bytes().get(..3).is_some_and(|b| b[0] == b' ' && b[1].is_ascii_digit() && b[2].is_ascii_digit()) { self.at += 1; word(self) }
        let text = &self.src[from..self.at];
        let at = (from as u32, self.at as u32);
        if text.is_empty() { return wrong(self.here(), "here should be a value") }
        match text { "true" => return Ok(Value::Bool(true)), "false" => return Ok(Value::Bool(false)), _ => {} }
        if text.get(..10).is_some_and(is_day) || text.as_bytes().get(2) == Some(&b':') && text.as_bytes()[0].is_ascii_digit() { return Ok(Value::Date(text.into())) }
        let bad = || wrong(at, format!("`{text}` is no value; a text needs quotes"));
        let (sign, digits) = match text.as_bytes()[0] { b'+' => ("", &text[1..]), b'-' => ("-", &text[1..]), _ => ("", text) };
        if matches!(digits, "inf" | "nan") { return Ok(Value::Broken(if digits == "nan" { f64::NAN } else if sign.is_empty() { f64::INFINITY } else { f64::NEG_INFINITY })) }
        // A `_` stands between two digits.
        let b = digits.as_bytes();
        if (0..b.len()).any(|i| b[i] == b'_' && !(i > 0 && b[i - 1].is_ascii_hexdigit() && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit))) { return bad() }
        let plain = digits.replace('_', "");
        for (begin, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
            if let Some(d) = plain.strip_prefix(begin) {
                if digits.len() != text.len() || d.is_empty() || digits.as_bytes()[2] == b'_' || !d.chars().all(|c| c.is_digit(base)) { return bad() }
                return i64::from_str_radix(d, base).map(Value::Whole).or_else(|_| wrong(at, "this number is too large"));
            }
        }
        let whole = plain.split(['.', 'e', 'E']).next().unwrap_or("");
        let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        if !is_digits(whole) || whole.len() > 1 && whole.starts_with('0') { return bad() }
        if whole.len() == plain.len() { return format!("{sign}{plain}").parse().map(Value::Whole).or_else(|_| wrong(at, "this number is too large")) }
        let (front, power) = plain.split_once(['e', 'E']).map_or((&*plain, None), |(a, b)| (a, Some(b)));
        if front.split_once('.').is_some_and(|f| !is_digits(f.1)) || power.is_some_and(|p| !is_digits(p.strip_prefix(['+', '-']).unwrap_or(p))) { return bad() }
        format!("{sign}{plain}").parse().map(Value::Broken).or_else(|_| bad())
    }
    /// A text in one line. `q`: which quotes.
    fn text(&mut self, q: u8) -> Res<String> {
        let from = self.at;
        self.at += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.rest().chars().next().filter(|c| *c != '\n') else { return wrong((from as u32, self.at as u32), "this text has no end") };
            if self.eat(q) { return Ok(out) }
            if c == '\\' && q == b'"' { self.escape(&mut out)?; continue }
            if is_control(c) { return wrong(self.here(), "a control character is not allowed in a text; write it as `\\u....`") }
            out.push(c);
            self.at += c.len_utf8();
        }
    }
    fn long_text(&mut self, q: u8) -> Res<String> {
        let from = self.at;
        self.at += 3;
        self.new_line();
        let mut out = String::new();
        loop {
            let Some(c) = self.rest().chars().next() else { return wrong((from as u32, from as u32 + 3), "this text has no end") };
            if self.rest().as_bytes().starts_with(&[q; 3]) {
                self.at += 3;
                // Up to two more quotes belong to the text.
                for _ in 0..2 { if self.eat(q) { out.push(q as char) } }
                return Ok(out);
            }
            if self.new_line() { out.push('\n'); continue }
            if c == '\\' && q == b'"' {
                // At the end of a line it takes away all space up to the next text.
                let after = self.rest()[1..].trim_start_matches([' ', '\t']);
                if after.starts_with('\n') || after.starts_with("\r\n") {
                    self.at += 1;
                    loop { self.space(); if !self.new_line() { break } }
                    continue;
                }
                self.escape(&mut out)?;
                continue;
            }
            if is_control(c) { return wrong(self.here(), "a control character is not allowed in a text; write it as `\\u....`") }
            out.push(c);
            self.at += c.len_utf8();
        }
    }
    fn escape(&mut self, out: &mut String) -> Res<()> {
        let from = self.at;
        let kind = self.src.as_bytes().get(from + 1).copied();
        self.at += 2;
        out.push(match kind {
            Some(b'b') => '\u{8}', Some(b't') => '\t', Some(b'n') => '\n', Some(b'f') => '\u{c}', Some(b'r') => '\r', Some(b'e') => '\u{1b}', Some(b'"') => '"', Some(b'\\') => '\\',
            Some(k @ (b'x' | b'u' | b'U')) => {
                let n = match k { b'x' => 2, b'u' => 4, _ => 8 };
                let c = self.src.get(self.at..self.at + n).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit())).and_then(|h| char::from_u32(u32::from_str_radix(h, 16).ok()?));
                let Some(c) = c else { return wrong((from as u32, self.at as u32), "this is no character") };
                self.at += n;
                c
            }
            _ => return wrong((from as u32, from as u32 + 1), "after `\\` stands one of `b t n f r e \" \\ x u U`"),
        });
        Ok(())
    }
}
/// What no text and no comment may have in it.
fn is_control(c: char) -> bool { c != '\t' && (c < ' ' || c == '\u{7f}') }

#[cfg(test)]
mod tests {
    use super::*;
    fn show(v: &Value) -> String {
        match v {
            Value::Text(t) => format!("{t:?}"), Value::Whole(n) => n.to_string(), Value::Broken(n) => format!("{n:?}"), Value::Bool(b) => b.to_string(), Value::Date(d) => format!("<{d}>"),
            Value::List(l) => format!("[{}]", l.iter().map(|i| show(&i.value)).collect::<Vec<_>>().join(",")),
            Value::Table(t) => format!("{{{}}}", t.entries.iter().map(|e| format!("{}={}", e.key, show(&e.item.value))).collect::<Vec<_>>().join(",")),
        }
    }
    #[test]
    fn values() {
        for (src, want) in [
            ("a = 1 # x\n b='c\\d'\r\n\"e f\" = \"\\u00e9\\t\\\"\"", r#"{a=1,b="c\\d",e f="é\t\""}"#),
            ("a.b.c = 1\na.b.d = 2\na.e = 3", "{a={b={c=1,d=2},e=3}}"),
            ("[a.b]\nx = 1\n[a]\ny = 2\n[a.c]\n", "{a={b={x=1},y=2,c={}}}"),
            ("[[p]]\nn = 1\n[p.q]\nm = 2\n[[p]]\n[[p.r]]\nk = 3\n[[p.r]]", "{p=[{n=1,q={m=2}},{r=[{k=3},{}]}]}"),
            ("a = [1, 2,\n # x\n 3,]\nb = []\nc = { x = 1, y.z = [ { } ] }", "{a=[1,2,3],b=[],c={x=1,y={z=[{}]}}}"),
            ("a = \"\"\"\none\n  two \\\n   three\"\"\"\"\nb = '''x\\n'''", r#"{a="one\n  two three\"",b="x\\n"}"#),
            ("a = +1_000\nb = -0\nc = 0xff\nd = 1.5e3\ne = -0.25\nf = 1e-2\ng = 0b101\nh = 0o17", "{a=1000,b=0,c=255,d=1500.0,e=-0.25,f=0.01,g=5,h=15}"),
            ("a = 2024-01-02\nb = 2024-01-02 03:04:05Z\nc = 03:04:05\nd = true", "{a=<2024-01-02>,b=<2024-01-02 03:04:05Z>,c=<03:04:05>,d=true}"),
            ("a = { b = 1, # x\n c = 2,\n}\nd = {\n}\ne = \"\\x41\\xe9\\e\"", r#"{a={b=1,c=2},d={},e="Aé\u{1b}"}"#),
            ("\u{feff}[package]\nname = \"x\"", r#"{package={name="x"}}"#), ("", "{}"), ("3.14 = 1\n1e5 = 2", "{3={14=1},1e5=2}"),
        ] { assert_eq!(read(src).map(|t| show(&Value::Table(t))), Ok(want.to_string()), "{src}") }
    }
    #[test]
    fn errors() {
        for (src, at, message) in [
            ("a = 1\na = 2", (6, 7), "the key `a` is there twice"), ("[a]\n[a]", (5, 6), "the key `a` is there twice"), ("a = {}\n[a.b]", (8, 9), "the key `a` is there twice"),
            ("a.b = 1\n[a]", (9, 10), "the key `a` is there twice"), ("a = []\n[[a]]", (9, 10), "the key `a` is there twice"), ("[a.b]\n[a]\nb.c = 1", (10, 11), "the key `b` is there twice"),
            ("[[a]]\n[a]", (7, 8), "the key `a` is there twice"), ("a = 1\n[a.b]", (7, 8), "the key `a` is there twice"), ("a = {b = 1}\na.c = 2", (12, 13), "the key `a` is there twice"),
            ("a = x", (4, 5), "`x` is no value; a text needs quotes"), ("a = 01", (4, 6), "`01` is no value; a text needs quotes"), ("a = 1__0", (4, 8), "`1__0` is no value; a text needs quotes"),
            ("a = 1.", (4, 6), "`1.` is no value; a text needs quotes"), ("a =", (3, 3), "here should be a value"), ("a = 'x", (4, 6), "this text has no end"), ("a = \"\"\"x", (4, 7), "this text has no end"),
            ("a = 1 b = 2", (6, 7), "the line should end here"), ("[a", (2, 2), "`]` is missing"), ("[[a]", (4, 4), "`]]` is missing"), ("a", (1, 1), "`=` is missing after the key"), ("= 1", (0, 1), "here should be a key"),
            ("a = [1 2]", (7, 8), "`,` or `]` is missing"), ("a = {b = 1,,}", (11, 12), "here should be a key"), ("a = {b = 1 c = 2}", (11, 12), "`,` or `}` is missing"),
            ("a = \"\\y\"", (5, 6), "after `\\` stands one of `b t n f r e \" \\ x u U`"), ("a = \"\\x4\"", (5, 7), "this is no character"), ("a = \"\\ud800\"", (5, 7), "this is no character"), ("a = 99999999999999999999", (4, 24), "this number is too large"), ("a = \"\u{1}\"", (5, 6), "a control character is not allowed in a text; write it as `\\u....`"),
        ] { assert_eq!(read(src), Err(Wrong { at, message: message.into() }), "{src}") }
    }
}
