// f9d9cf0f3. Rust prints a multiline Custom struct. Pon prints a single line.
// A writer refusing ": " also misses this field delimiter in Pon.
// io.pon Debug for IoError manually writes the struct. Use debug_struct
// to honor alternate formatting and propagate each writer error.
fn main() {
    println!("{:#?}", std::io::Error::other("bad"));
}
