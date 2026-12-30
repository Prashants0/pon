use std::fmt::{self, Debug, Display};
struct A { t: String, v: Vec<String> } impl A { fn f(&self) -> Option<usize> { println!("{:?}", Some(&&self.t[1..3])); let x: &dyn Debug = &&self.t[2..]; println!("{x:?}"); let y = &&self.v[0][1..]; Some(y.len()) } }
fn p(x: &&str) { println!("{x}|"); } fn q<T: Display + ?Sized>(x: &T) { println!("{x}!"); } fn k(b: &Box<String>) { p(&&b[1..]); }
struct W<'a>(&'a &'a str); impl fmt::Display for W<'_> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(self.0) } }
fn main() {
    let a = A { t: "hello".to_string(), v: vec!["wörld".to_string()] }; println!("{:?}", a.f()); let s = String::from("hello"); let x = &&s[1..3]; println!("{x:?}"); let l = "abc"; let y = &&l[..2]; let z = &&&l[1..]; println!("{y} {z} {}", ***z == *"bc"); p(&&s[2..]); q(&&s[..1]); q(&s[..1]); k(&Box::new(s.clone()));
    println!("{}", W(&&s[3..])); let v = ["b", "el", "z"]; println!("{} {:?}", v.contains(&&s[1..3]), v.iter().position(|x| x == &&s[1..3])); let n = 1; let r = match &&s[n..] { w if w.len() == 4 => w.len(), _ => 0 }; println!("{r}"); let t = (&&s[1..2], 3); println!("{t:?}"); let c = [&&s[0..1], &&s[4..]]; println!("{c:?}"); let f = |i: usize| s[i..].len(); println!("{}", f(2)); let m = std::collections::HashMap::from([("el", 1)]); println!("{:?} {}", m.get(&&s[1..3]), m[&s[1..3]]); let b = &(&s[1..3]); println!("{}", b.to_string() + b); let u = &&s.trim()[1..]; println!("{u}"); let e = &&mut s.clone()[1..]; println!("{e}");
}
