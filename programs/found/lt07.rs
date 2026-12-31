// rustc (edition 2024, debug & -O): prints true
// tovi65 (debug & --release): error[too-deep]: this type is nested too deeply (MAX_NEST = 24 in written.rs:371 refuses legal nested generic types like 25..250-deep Option)
fn main() {
    let x: Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<Option<i32>>>>>>>>>>>>>>>>>>>>>>>>> =
        Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(Some(1)))))))))))))))))))))))));
    println!("{}", x.is_some());
}
