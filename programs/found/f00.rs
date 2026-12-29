mod shapes {
    pub trait Area { fn area(&self) -> f64; fn name(&self) -> String { "shape".to_string() } }
    pub mod round { use super::Area; pub struct Circle { pub r: f64 } impl Area for Circle { fn area(&self) -> f64 { self.r * self.r * super::PI } } }
    const PI: f64 = 3.0;
    #[derive(Debug, Clone, Copy, PartialEq)] pub struct Sq(pub f64);
    impl Area for Sq { fn area(&self) -> f64 { self.0 * self.0 } fn name(&self) -> String { format!("sq{}", self.0) } }
    pub(crate) fn all() -> Vec<Box<dyn Area>> { vec![Box::new(Sq(2.0)), Box::new(round::Circle { r: 1.0 })] }
}
use shapes::{Area as _, round::Circle, *};
macro_rules! show { ($($e:expr),*) => { $( println!("{} {}", $e.name(), $e.area()); )* }; }
struct G(&'static str); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn mk(s: &'static str) -> G { println!("make {s}"); G(s) }
fn find(m: &[Vec<i32>], x: i32) -> Option<(usize, usize)> { let mut r = None; 'a: for (i, v) in m.iter().enumerate() { for (j, y) in v.iter().enumerate() { if *y == x { r = Some((i, j)); break 'a; } if *y < 0 { continue 'a; } } } r }
fn main() {
    show!(Sq(3.0), Circle { r: 2.0 }); for s in all() { println!("{}", s.area()); }
    let _a = mk("a"); let _ = mk("b"); mk("c"); { let v = vec![mk("d"), mk("e")]; println!("{}", v.len()); }
    let o = Some(mk("f")); if let Some(g) = &o { println!("has {}", g.0); } drop(o);
    let mut z = mk("g"); z = mk("h"); println!("{}", z.0); let t = (mk("i"), mk("j")); let (x, _) = t; println!("{}", x.0);
    println!("{:?} {:?}", find(&[vec![1, -1, 5], vec![4, 5]], 5), find(&[], 1));
}
