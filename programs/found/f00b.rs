use std::collections::HashMap;
macro_rules! twice { ($e:expr) => { $e * 2 }; }
macro_rules! maxm { ($x:expr) => { $x }; ($x:expr, $($r:expr),+ $(,)?) => {{ let a = $x; let b = maxm!($($r),+); if a > b { a } else { b } }}; }
macro_rules! map { ($($k:expr => $v:expr),* $(,)?) => {{ let mut m = HashMap::new(); $( m.insert($k, $v); )* m }}; }
macro_rules! swap_hyg { ($a:ident, $b:ident) => { let t = $a; $a = $b; $b = t; }; }
macro_rules! point { ($n:ident { $($f:ident : $t:ty),* }) => {
    #[derive(Debug, Clone, PartialEq)] struct $n { $($f: $t),* }
    impl $n { fn names() -> Vec<&'static str> { vec![$(stringify!($f)),*] } } }; }
macro_rules! ops { ($($name:ident = $op:tt;)*) => { $( fn $name(a: i64, b: i64) -> i64 { a $op b } )* }; }
macro_rules! count { () => { 0usize }; ($h:tt $($t:tt)*) => { 1usize + count!($($t)*) }; }
macro_rules! kind { (0) => { "zero" }; ($l:literal) => { "literal" }; ($i:ident) => { "ident" }; ($($t:tt)*) => { "tokens" }; }
macro_rules! small { ($p:pat) => { |x: i32| match x { $p => true, _ => false } }; }
macro_rules! block { ($b:block) => { $b }; }
macro_rules! matrix { ($([$($x:expr),*]),*) => { vec![$(vec![$($x),*]),*] }; }
point!(P { x: i32, y: Vec<u8> });
ops! { add = +; sub = -; shl = <<; and = &; }
fn main() {
    println!("{} {}", twice!(1 + 2), -twice!(3) + 1);
    println!("{} {}", maxm!(3, 9, 4,), maxm!(1.5));
    let m = map! { "a" => 1, "b" => 2 + 3 }; let mut k: Vec<_> = m.iter().collect(); k.sort(); println!("{k:?}");
    let mut a = 1; let mut b = 2; let t = 77; swap_hyg!(a, b); println!("{a} {b} {t}");
    let p = P { x: 1, y: vec![2] }; println!("{p:?} {:?} {}", P::names(), p == p.clone());
    println!("{} {} {} {}", add(1, 2), sub(1, 2), shl(1, 5), and(6, 3));
    println!("{} {}", count!(a b (c d) [e] + -), count!());
    println!("{} {} {} {}", kind!(0), kind!("s"), kind!(foo), kind!(a + b));
    println!("{} {}", small!(1..=5)(3), small!(1 | 9)(4));
    println!("{}", block!({ let z = 4; z * z }));
    println!("{:?}", matrix!([1, 2], [3], [5, 6, 7]));
    let v: Vec<i32> = vec![]; println!("{}", twice!(v[a as usize]));
}
