// Fault (Medium): refuses valid Rust that 8c621ecf accepts: `partial_cmp`, `lt`, `ge` as a method (or `PartialOrd::partial_cmp`)
// between tuples, arrays, slices, Vec, Option or Result whose number type is not written yet (`1`, `2.0`) or that hold `None`
// or an empty `vec![]`. `<` itself, `cmp`, and values with a known type are right. The message is wrong too:
// error[missing-trait]: `(f64, f64)` does not implement `PartialOrd<(f64, f64)>`.
// Place: crates/tovi_front/src/traits.rs:540 and :548 (c153fd5c): PartialOrd now goes the way of PartialEq: if the other side is
// not known, the answer is Wait and both sides are no longer made the same type; an open number then ends as "no". (`.eq` on such
// values was refused before already, by the same way.) A user type or a library type with several orders (PathBuf) needs the
// Wait; a tuple, array, slice, Vec, Option or Result can only be ordered with its own kind.
// How to see it: tovi check yg03.rs      expected (rustc): prints the lines below; got: 7 errors
// Some(Less) Some(Less) Some(Greater) / Some(Less) true / Some(Greater) Some(Less)
fn main() {
    let (x, y) = (1.0, 2.0);
    let a = [1, 2, 3];
    let v = vec![1.5, 2.5];
    println!("{:?} {:?} {:?}", (x, y).partial_cmp(&(y, x)), a.partial_cmp(&[1, 2, 4]), v.partial_cmp(&vec![1.5]));
    println!("{:?} {}", Some(1.5).partial_cmp(&Some(2.5)), (1, 2.0).lt(&(1, 3.0)));
    let known: f64 = x;
    println!("{:?} {:?}", Some(known).partial_cmp(&None), Vec::new().partial_cmp(&vec![known]));
}
