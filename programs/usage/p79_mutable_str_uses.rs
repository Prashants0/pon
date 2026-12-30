use std::borrow::Cow; use std::rc::Rc;
fn up(s: &mut str) { s.make_ascii_uppercase() }
fn words<'a>(mut s: &'a mut str) -> Vec<&'a mut str> { let mut v = vec![]; while let Some(i) = s.find(' ') { let (a, b) = s.split_at_mut(i); v.push(a); s = b.get_mut(1..).unwrap(); } v.push(s); v }
fn cap(s: &mut str) { if let Some(f) = s.get_mut(0..1) { f.make_ascii_uppercase() } }
fn main() {
    let mut t = String::from("the quick brown fox"); for w in words(&mut t) { cap(w); } println!("{t}");
    { let mut w = words(&mut t); w.sort(); println!("{w:?}"); w.reverse(); let j: Vec<String> = w.iter().map(|x| x.to_string()).collect(); println!("{}", j.join("-")); }
    let mut b: Box<str> = "box".into(); up(&mut b); b[1..].make_ascii_lowercase(); println!("{b}");
    let mut c = Cow::Borrowed("cow"); up(c.to_mut()); println!("{c}");
    let mut r: Rc<str> = "rc".into(); if let Some(s) = Rc::get_mut(&mut r) { up(s) } println!("{r}");
    let mut v = vec![String::from("a"), String::from("b")]; v.iter_mut().for_each(|s| up(s)); for s in v.iter_mut() { s.push('!'); up(s) } println!("{v:?}");
    let mut o = Some(String::from("opt")); if let Some(s) = o.as_deref_mut() { up(s) } println!("{o:?}"); o.as_mut().map(|s| s.as_mut_str().make_ascii_lowercase()); println!("{o:?}");
    let s: &'static mut str = String::from("leak").leak(); up(s); let q: &'static str = s; println!("{q}");
    let mut e = String::new(); up(&mut e); up(&mut e[..]); println!("{e:?} {}", e.as_mut_str().is_empty());
    let mut a = *b"bytes"; let x = std::str::from_utf8_mut(&mut a).unwrap(); up(x); println!("{x}"); println!("{:?}", a); println!("{:?}", std::str::from_utf8_mut(&mut [255, 1]));
    let mut t = String::from("tup"); let p = (&mut *t, 1); up(p.0); let y: &mut str = p.0; println!("{} {y:>5} {:?}", y.trim_start_matches('T'), y.char_indices().rev().next());
}
