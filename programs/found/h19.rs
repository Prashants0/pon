// a: a hand-written `lt` is not used by `<` of &, Box, tuples and derived types.
// rustc 1.100.1: prints `true true`
// Tovi: prints `false false`
// Place: lower/own.rs `same_values`: all orders go through partial_cmp.
use std::cmp::Ordering;
#[derive(PartialEq)] struct N(i32);
impl PartialOrd for N { fn partial_cmp(&self, _: &N) -> Option<Ordering> { None } fn lt(&self, _: &N) -> bool { true } }
fn main() { println!("{} {}", N(1) < N(2), &N(1) < &N(2)); }
