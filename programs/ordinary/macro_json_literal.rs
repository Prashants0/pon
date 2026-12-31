//! Collections written like in other languages: `hashmap!`, `set!`, and JSON.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Display, Write};

#[macro_export]
macro_rules! hashmap {
    () => { ::std::collections::HashMap::new() };
    ($($k:expr => $v:expr),+ $(,)?) => {{
        let mut m = ::std::collections::HashMap::with_capacity(hashmap!(@count $($k),*));
        $(m.insert($k, $v);)+
        m
    }};
    (@count) => { 0usize };
    (@count $one:expr $(, $rest:expr)*) => { 1usize + hashmap!(@count $($rest),*) };
}

macro_rules! set {
    ($($x:expr),* $(,)?) => { [$($x),*].into_iter().collect::<BTreeSet<_>>() };
}

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

macro_rules! from {
    ($($t:ty => |$x:ident| $e:expr),* $(,)?) => { $(impl From<$t> for Json { fn from($x: $t) -> Json { $e } })* };
}
from! {
    bool => |b| Json::Bool(b),
    f64 => |n| Json::Number(n),
    i32 => |n| Json::Number(n.into()),
    &str => |s| Json::Text(s.to_string()),
    String => |s| Json::Text(s),
    Vec<Json> => |v| Json::List(v),
}
impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(x: Option<T>) -> Json {
        x.map_or(Json::Null, Into::into)
    }
}

macro_rules! json {
    (null) => { Json::Null };
    ([ $($item:tt),* $(,)? ]) => { Json::List(vec![ $(json!($item)),* ]) };
    ({ $($key:literal : $value:tt),* $(,)? }) => {{
        #[allow(unused_mut)]
        let mut map = BTreeMap::new();
        $( map.insert(String::from($key), json!($value)); )*
        Json::Object(map)
    }};
    ($other:expr) => { Json::from($other) };
}

impl Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => write!(f, "{b}"),
            Json::Number(n) => write!(f, "{n}"),
            Json::Text(s) => {
                f.write_char('"')?;
                for c in s.chars() {
                    match c {
                        '"' | '\\' => write!(f, "\\{c}")?,
                        '\n' => f.write_str("\\n")?,
                        c if c.is_control() => write!(f, "\\u{:04x}", c as u32)?,
                        c => f.write_char(c)?,
                    }
                }
                f.write_char('"')
            }
            Json::List(v) => {
                f.write_str("[")?;
                for (i, x) in v.iter().enumerate() {
                    if i > 0 { f.write_str(",")?; }
                    write!(f, "{x}")?;
                }
                f.write_str("]")
            }
            Json::Object(m) => {
                f.write_str("{")?;
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 { f.write_str(",")?; }
                    write!(f, "{}:{v}", Json::Text(k.clone()))?;
                }
                f.write_str("}")
            }
        }
    }
}

fn main() {
    let ages: HashMap<&str, u32> = hashmap! { "ann" => 31, "bob" => 27, "cid" => 45, };
    let mut names: Vec<_> = ages.iter().collect();
    names.sort();
    println!("{names:?}");
    let empty: HashMap<i32, i32> = hashmap!();
    println!("{} {}", empty.len(), hashmap!(1 => 'a')[&1]);
    let primes = set![7, 2, 5, 3, 2];
    println!("{primes:?} {}", primes.contains(&5));

    let port = 8000;
    let doc = json!({
        "name": "tovi \"test\"",
        "port": (port + 80),
        "tags": ["a", "b\n", null, true, [1, 2.5, []]],
        "nested": { "deep": { "er": null }, "none": (None::<i32>), "some": (Some("x")) },
        "neg": (-3)
    });
    println!("{doc}");
    if let Json::Object(m) = &doc {
        println!("{:?}", m.keys().collect::<Vec<_>>());
        println!("{:?}", m["tags"]);
    }
    println!("{}", json!(null) == Json::Null);
    println!("{:#?}", json!([{ "x": 1 }, false]));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts() {
        assert_eq!(hashmap!(@count 1, 2, 3), 3);
        assert_eq!(set![1, 1, 1].len(), 1);
    }
    #[test]
    fn prints() {
        assert_eq!(json!([1, "a", {}]).to_string(), r#"[1,"a",{}]"#);
        assert_eq!(json!({"b": 1, "a": 2}).to_string(), "{\"a\":2,\"b\":1}");
    }
}
