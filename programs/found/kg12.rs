// Both debug and release: rustc prints "9", Pon rejects error[assign-while-borrowed] on nested array indexing; pon55 does it too.
fn main() {
    let mut a = [[1, 2], [3, 4]];
    let x = a[0][{ a[0][0] = 9; 0 }];
    println!("{}", x);
}
