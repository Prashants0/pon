type R0 = (u64, u64);
type R1 = Result<R0, u64>;
type R2 = Result<R1, u64>;
type R3 = Result<R2, u64>;
type R4 = Result<R3, u64>;
type R5 = Result<R4, u64>;
type R6 = Result<R5, u64>;
type R7 = Result<R6, u64>;
type R8 = Result<R7, u64>;
type R9 = Result<R8, u64>;
type R10 = Result<R9, u64>;
type R11 = Result<R10, u64>;
type R12 = Result<R11, u64>;
type R13 = Result<R12, u64>;
type R14 = Result<R13, u64>;
type R15 = Result<R14, u64>;
type R16 = Result<R15, u64>;
type R17 = Result<R16, u64>;
type R18 = Result<R17, u64>;
type R19 = Result<R18, u64>;
type R20 = Result<R19, u64>;
type R21 = Result<R20, u64>;
type R22 = Result<R21, u64>;
fn f(x: u64) -> R22 { if x == 0 { Err(5) } else { Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok(Ok((x, 2))))))))))))))))))))))) } }
fn main() { println!("{:?} {:?}", f(0), f(1)); }
