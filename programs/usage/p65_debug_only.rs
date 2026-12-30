// What only a debug build checks.
fn half(x: i32) -> i32 { debug_assert!(x % 2 == 0, "odd: {x}"); debug_assert!(x > -100); debug_assert_eq!(x / 2 * 2, x); debug_assert_ne!(x, 13, "bad {}", 1); x / 2 }
const fn c(x: u32) -> u32 { debug_assert!(x > 0); x + 1 }
const K: u32 = c(4);
static T: [u32; c(1) as usize] = [K; 2];
fn main() {
    println!("{} {K} {T:?}", half(8));
    if cfg!(debug_assertions) { println!("debug") } else { println!("release") }
    let d = cfg!(debug_assertions); println!("{}", d as i32 + 1);
    println!("{:?}", [cfg!(debug_assertions), true]); println!("{}", !cfg!( debug_assertions ) && d);
    let mut n = 0; debug_assert!({ n += 1; true }); println!("{n}");
    let v = if !cfg!(debug_assertions) { 1 } else { 2 }; println!("{v}");
    let u = debug_assert!(true); println!("{u:?}");
    match 3 { 3 => debug_assert!(true), _ => debug_assert!(false) }
    while cfg!(debug_assertions) { println!("once"); break }
    let f = |x: i32| debug_assert!(x > 0, "neg"); f(1);
    debug_assert!(true);
    debug_assert!(matches!(Some(1), Some(_)));
}
