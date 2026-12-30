use std::convert::Infallible;
enum E { V, W(Infallible) }
struct P { e: E }
fn f(p: P, a: [E; 1]) { let E::V = p.e; let [E::V] = a; match (E::V, 1u8) { (E::V, n) => println!("{n}") } }
fn main() { f(P { e: E::V }, [E::V]); let x: Result<Vec<u8>, Infallible> = Ok(vec![1]); let Ok(y) = x; println!("{:?}", y); }
