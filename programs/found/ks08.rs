// rustc (debug & -O): compiles and prints "18"; Tovi (debug & --release): error[internal-error] `<S18 as Tr>::C` failed without an error.
trait Tr { const C: i32; }
struct S18; impl Tr for S18 { const C: i32 = S17::C + 1; }
struct S17; impl Tr for S17 { const C: i32 = S16::C + 1; }
struct S16; impl Tr for S16 { const C: i32 = S15::C + 1; }
struct S15; impl Tr for S15 { const C: i32 = S14::C + 1; }
struct S14; impl Tr for S14 { const C: i32 = S13::C + 1; }
struct S13; impl Tr for S13 { const C: i32 = S12::C + 1; }
struct S12; impl Tr for S12 { const C: i32 = S11::C + 1; }
struct S11; impl Tr for S11 { const C: i32 = S10::C + 1; }
struct S10; impl Tr for S10 { const C: i32 = S9::C + 1; }
struct S9; impl Tr for S9 { const C: i32 = S8::C + 1; }
struct S8; impl Tr for S8 { const C: i32 = S7::C + 1; }
struct S7; impl Tr for S7 { const C: i32 = S6::C + 1; }
struct S6; impl Tr for S6 { const C: i32 = S5::C + 1; }
struct S5; impl Tr for S5 { const C: i32 = S4::C + 1; }
struct S4; impl Tr for S4 { const C: i32 = S3::C + 1; }
struct S3; impl Tr for S3 { const C: i32 = S2::C + 1; }
struct S2; impl Tr for S2 { const C: i32 = S1::C + 1; }
struct S1; impl Tr for S1 { const C: i32 = S0::C + 1; }
struct S0; impl Tr for S0 { const C: i32 = 0; }
fn main() { println!("{}", S18::C); }
