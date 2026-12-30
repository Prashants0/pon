use std::fmt::Write; use std::collections::HashMap; use std::rc::Rc;
fn up(s: &mut str) { s.make_ascii_uppercase(); }
fn first(s: &mut str) -> Option<&mut str> { let n = s.chars().next()?.len_utf8(); s.get_mut(..n) }
fn title(s: &mut str) { if let Some(f) = s.get_mut(0..1) { f.make_ascii_uppercase(); } }
fn twice<'a>(a: &'a mut str, b: &'a mut str) -> [&'a mut str; 2] { [a, b] }
fn gene<T: AsRef<str> + ?Sized>(t: &mut T) -> usize { t.as_ref().len() }
struct W<'a> { name: &'a mut str, n: usize }
impl W<'_> { fn cap(&mut self) -> &str { let n = self.n; self.name[..n].make_ascii_uppercase(); self.name } }
trait Shout { fn shout(&mut self); } impl Shout for str { fn shout(&mut self) { self.make_ascii_uppercase() } }
fn main() {
    let mut s = String::from("héllo wörld"); up(&mut s); println!("{s}"); s.make_ascii_lowercase(); println!("{s}"); up(&mut s[7..]); println!("{s}"); title(&mut s); println!("{s}");
    println!("{:?} {:?}", first(&mut s), first(&mut String::new())); { let r: &mut str = &mut s; r.make_ascii_lowercase(); println!("{r} {} {:?} {}", r.len(), r.to_string(), &*r == "x"); let q = &mut *r; q.make_ascii_uppercase(); println!("{}", r.starts_with('H')); }
    let mut b = [0u8; 4]; for c in ['a', 'é', '€', '😀'] { let r = c.encode_utf8(&mut b); println!("{r} {} {:?}", r.len(), r.as_bytes()); } println!("{b:?}"); let t: &str = 'x'.encode_utf8(&mut b); println!("{t}");
    let (x, y) = s.split_at_mut(3); x.make_ascii_lowercase(); println!("{x}|{y}"); std::mem::swap(&mut 1, &mut 2); println!("{:?}", s.split_at_mut_checked(2)); println!("{}", s);
    let m = s.as_mut_str(); m.make_ascii_lowercase(); println!("{m:>15}|"); let l: &'static mut str = String::from("leak").leak(); up(l); println!("{l}"); let l2: &'static str = l; println!("{l2}");
    let mut p = String::from("ab"); let mut q = String::from("cd"); for z in twice(&mut p, &mut q) { up(z); } println!("{p}{q}");
    let mut w = W { name: &mut p, n: 1 }; w.name.make_ascii_lowercase(); println!("{}", w.cap()); println!("{}", gene(&mut *q)); q.shout(); q[..].shout();
    let mut bs: Box<str> = "boxed".into(); bs.make_ascii_uppercase(); up(&mut bs); println!("{bs}"); let mut raw = *b"raw"; std::str::from_utf8_mut(&mut raw).unwrap().make_ascii_uppercase(); println!("{raw:?} {:?}", std::str::from_utf8_mut(&mut [255]).is_err());
    let mut v = vec![String::from("one"), "two".into()]; for t in v.iter_mut() { up(t); } for t in &mut v { t[1..].make_ascii_lowercase(); } println!("{v:?}"); let mut h: HashMap<&str, String> = HashMap::new(); h.insert("k", "v".into()); if let Some(t) = h.get_mut("k") { up(t); t.push('!'); } println!("{h:?}");
    let r: &mut str = &mut v[0]; let n = r.char_indices().filter(|(_, c)| c.is_lowercase()).count(); println!("{n} {:?} {:?} {}", r.find('n'), r.chars().rev().collect::<String>(), r.parse::<i32>().is_err()); let mut o = String::new(); write!(o, "{r}-{r:?}").unwrap(); println!("{o}"); println!("{:?}", s.get_mut(1..=1)); println!("{:?}", s.get_mut(..2)); println!("{:?}", s.get_mut(5..3)); let e: &mut str = Default::default(); println!("{e:?}"); let k: Rc<str> = (&*v[1]).into(); println!("{k}");
    println!("{}", match &*v[0] { "One" => 1, _ => 2 }); let c: &mut str = &mut v[0]; let up2 = |s: &mut str| s.make_ascii_uppercase(); up2(c); println!("{c}"); println!("{}", &*c > "A"); println!("{}", &*c == "ONE"); println!("{}", *c == *"ONE");
}
