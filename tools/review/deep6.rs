type R0 = (u64, u64);
type R1 = Result<R0, u64>;
type R2 = Result<R1, u64>;
type R3 = Result<R2, u64>;
type R4 = Result<R3, u64>;
type R5 = Result<R4, u64>;
type R6 = Result<R5, u64>;
fn f(x: u64) -> R6 { if x == 0 { Err(5) } else { Ok(Ok(Ok(Ok(Ok(Ok((x, 2))))))) } }
fn main() { println!("{:?} {:?}", f(0), f(1)); }
