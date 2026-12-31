// Fault (High): a 128-bit operation on integers whose type is only inferred later overwrites values of the code around it:
// a wrong number without a message, or a crash (exit 139). Debug builds only. Older than the review (e978e2a6 too).
// Place: crates/tovi_front/src/check.rs:1098. The flag CF ("needs more than one block") is set while the expression is
// checked, only if its type is 128 bits wide by then. For `k << 65` it is still an open integer type, so lowering
// (`keep`, `stable`, build_vector) holds values across the blocks of shift128 and of the overflow checks.
// How to see it: tovi run --no-daemon yf01.rs -- 0   (1, 2, 3)
// expected (rustc): 0: 184467440737095516228   1: [1, 18446744073709551616, 3]   2: [(3, 35, 9), (3, 1, 9)]
//                   3: (110680464442257309696, 27)
// got: 0: 184467440737095516217   1, 2, 3: killed by signal 11
fn g(a: u64, b: u128, c: u64) -> u128 {
    a as u128 + b + c as u128
}
fn main() {
    let which: u32 = std::env::args().nth(1).unwrap().parse().unwrap();
    let k = 5;
    let z = 7u64;
    match which {
        0 => println!("{}", g(z * 3, k << 65, z + 1) + g(z, k * k, z)),
        1 => {
            let v = vec![1, 1 << 64, 3];
            let w: &Vec<u128> = &v;
            println!("{w:?}");
        }
        2 => {
            let k = 3;
            let v = vec![(k, 7 * 5, k * k), (k, 7 / 5, k * k)];
            let w: &Vec<(i128, i128, i128)> = &v;
            println!("{w:?}");
        }
        _ => {
            let k = 3;
            let mut b = Box::new((1, 2));
            b.0 = k << 65;
            b.1 = k * 9;
            let w: &(u128, u128) = &b;
            println!("{w:?}");
        }
    }
}
