// Typical: maps and sets.
use std::collections::{HashMap, HashSet, BTreeMap, btree_map, hash_map::Entry};
use std::fmt::{self, Display, Write as _};
use std::iter::{self, FromIterator, Peekable};
use std::borrow::Cow;
use std::hash::{Hash, Hasher, DefaultHasher};
#[derive(Debug, Clone, PartialEq)]
pub enum Json { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<Json>), Obj(BTreeMap<String, Json>) }
impl Json {
    pub fn get(&self, path: &str) -> Option<&Json> {
        path.split('.').filter(|p| !p.is_empty()).try_fold(self, |j, key| match j { Json::Obj(m) => m.get(key), Json::Arr(v) => v.get(key.parse::<usize>().ok()?), _ => None })
    }
    fn depth(&self) -> usize { match self { Json::Arr(v) => 1 + v.iter().map(Json::depth).max().unwrap_or_default(), Json::Obj(m) => 1 + m.values().map(|j| j.depth()).max().unwrap_or(0), _ => 0 } }
}
impl Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Json::Null => f.write_str("null"), Json::Bool(b) => write!(f, "{b}"), Json::Num(n) => write!(f, "{n}"), Json::Str(s) => write!(f, "{}", quote(s)),
            Json::Arr(v) => { f.write_char('[')?; for (i, x) in v.iter().enumerate() { if i > 0 { f.write_char(',')? } x.fmt(f)? } f.write_char(']') }
            Json::Obj(m) => { f.write_char('{')?; let mut first = true; for (k, v) in m { if !std::mem::take(&mut first) { f.write_char(',')? } write!(f, "{}:{v}", quote(k))? } f.write_char('}') }
        }
    }
}
fn quote(s: &str) -> Cow<'_, str> {
    if s.chars().all(|c| !matches!(c, '"' | '\\' | '\n') && !c.is_control()) { return format!("\"{s}\"").into() }
    let mut o = String::with_capacity(s.len() + 2); o.push('"');
    for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o += r"\\", '\n' => o.push_str("\\n"), c if (c as u32) < 0x20 => write!(o, "\\u{:04x}", c as u32).unwrap(), c => o.push(c) } }
    o.push('"'); Cow::Owned(o)
}
struct P<I: Iterator<Item = char>> { it: Peekable<I>, line: usize }
impl<I: Iterator<Item = char>> P<I> {
    fn bump(&mut self) -> Option<char> { let c = self.it.next(); if c == Some('\n') { self.line += 1 } c }
    fn ws(&mut self) { while self.it.peek().is_some_and(|c| c.is_whitespace()) { self.bump(); } }
    fn eat(&mut self, c: char) -> Result<(), String> { self.ws(); match self.bump() { Some(d) if d == c => Ok(()), Some(d) => Err(format!("line {}: wanted {c:?}, got {d:?}", self.line)), None => Err(format!("line {}: wanted {c:?} at end", self.line)) } }
    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        Ok(match self.it.peek().copied() {
            None => return Err("end".into()),
            Some('{') => { self.bump(); let mut m = BTreeMap::new(); loop { self.ws(); if self.it.next_if_eq(&'}').is_some() { break } if !m.is_empty() { self.eat(',')?; self.ws(); } let k = self.string()?; self.eat(':')?; if let btree_map::Entry::Occupied(e) = m.entry(k.clone()) { return Err(format!("twice {:?}", e.key())) } let v = self.value()?; m.insert(k, v); } Json::Obj(m) }
            Some('[') => { self.bump(); let mut v = vec![]; loop { self.ws(); if self.it.next_if_eq(&']').is_some() { break } if !v.is_empty() { self.eat(',')?; } v.push(self.value()?); } Json::Arr(v) }
            Some('"') => Json::Str(self.string()?),
            Some(c) if c == '-' || c.is_ascii_digit() => { let mut s = String::new(); while let Some(c) = self.it.next_if(|c| matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')) { s.push(c) } Json::Num(s.parse().map_err(|e: std::num::ParseFloatError| e.to_string())?) }
            Some(_) => { let w = String::from_iter(iter::from_fn(|| self.it.next_if(char::is_ascii_alphabetic))); match &w[..] { "null" => Json::Null, "true" | "false" => Json::Bool(w == "true"), _ => return Err(format!("line {}: what is {w:?}?", self.line)) } }
        })
    }
    fn string(&mut self) -> Result<String, String> {
        self.eat('"')?; let mut s = String::new();
        loop { match self.bump().ok_or_else(|| "open string".to_string())? { '"' => break Ok(s), '\\' => s.push(match self.bump() { Some('n') => '\n', Some('t') => '\t', Some('u') => { let h: String = self.it.by_ref().take(4).collect(); u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER) } Some(c) => c, None => return Err("open escape".to_owned()) }), c => s.push(c) } }
    }
}
impl std::str::FromStr for Json { type Err = String; fn from_str(s: &str) -> Result<Json, String> { let mut p = P { it: s.chars().peekable(), line: 1 }; let v = p.value()?; p.ws(); match p.it.next() { None => Ok(v), Some(c) => Err(format!("more: {c}")) } } }
impl From<Vec<Json>> for Json { fn from(v: Vec<Json>) -> Self { Json::Arr(v) } }
impl<T: Into<Json>> FromIterator<T> for Json { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { Json::Arr(i.into_iter().map(Into::into).collect()) } }
impl From<i32> for Json { fn from(n: i32) -> Self { Json::Num(n.into()) } }
struct Lru<K, V> { cap: usize, tick: u64, m: HashMap<K, (u64, V)> }
impl<K: Eq + Hash + Clone, V> Lru<K, V> {
    fn get_or<F>(&mut self, k: K, f: F) -> &mut V where F: FnOnce(&K) -> V {
        self.tick += 1;
        if self.m.len() >= self.cap && !self.m.contains_key(&k) { let old = self.m.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()).unwrap(); self.m.remove(&old); }
        let t = self.tick;
        match self.m.entry(k) { Entry::Occupied(mut e) => { e.get_mut().0 = t; &mut e.into_mut().1 } Entry::Vacant(e) => { let v = f(e.key()); &mut e.insert((t, v)).1 } }
    }
}
fn primes(n: usize) -> Vec<usize> { let mut s = vec![true; n + 1]; s[..2].fill(false); let mut i = 2; while i * i <= n { if s[i] { (i * i..=n).step_by(i).for_each(|j| s[j] = false) } i += 1 } s.iter().enumerate().filter_map(|(i, &p)| p.then_some(i)).collect() }
fn hash<T: Hash + ?Sized>(t: &T) -> u64 { let mut h = DefaultHasher::new(); t.hash(&mut h); h.finish() }
fn main() {
    let src = "{\"a\": [1, 2.5e3, -0.125, {\"b\": null}],\n \"s\": \"q\\\"x\\u0041\\n\", \"t\": true, \"\": []}";
    let j: Json = src.parse().unwrap();
    println!("{j} {}", j.depth());
    println!("{:?} {:?} {:?}", j.get("a.3.b"), j.get("a.9"), j.get("a.1"));
    assert_eq!(j.to_string().parse::<Json>().as_ref(), Ok(&j));
    for bad in ["{\"a\" 1}", "[1,\n2", "tru", "{\"a\":1,\"a\":2}", "\"abc", "1 2", "[1e]"] { println!("{:?}", bad.parse::<Json>()); }
    println!("{} {:#?}", (1..4).collect::<Json>(), Json::from(vec![Json::Null, Json::Str("x".into())]));
    let mut l = Lru { cap: 2, tick: 0, m: HashMap::new() }; let mut made = 0;
    for w in ["a", "b", "a", "c", "b"] { *l.get_or(w, |k| { made += 1; k.len() }) += 1; }
    let mut left: Vec<_> = l.m.into_iter().map(|(k, (_, v))| (k, v)).collect(); left.sort(); println!("{left:?} {made}");
    let p = primes(60); println!("{p:?} {}", p.windows(2).filter(|w| w[1] - w[0] == 2).count());
    println!("{} {}", hash("abc") == hash(&String::from("abc")), hash(&(1u8, 'x')) == hash(&(1u8, 'y')));
    let a: HashSet<i32> = (1..6).collect(); let b = HashSet::from([4, 5, 6]); let mut c: Vec<_> = a.intersection(&b).chain(b.difference(&a)).copied().collect(); c.sort_unstable(); println!("{c:?}");
    let mut s = String::new(); for (i, line) in "one two\nthree".lines().enumerate() { writeln!(&mut s, "{i:02}: {line:>8}").unwrap() } print!("{s}");
    println!("{:?}", "a=1;b=2;;c".split(';').map(|kv| kv.split_once('=')).collect::<Vec<_>>());
    println!("{:?}", "Hello World".chars().rev().map(|c| if c.is_uppercase() { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() }).collect::<String>());
    println!("{}", i64::pow(3, 4) + 7i64.rem_euclid(-3) + (-7i64).div_euclid(2) + "ff".chars().filter_map(|c| c.to_digit(16)).map(i64::from).sum::<i64>());
}
