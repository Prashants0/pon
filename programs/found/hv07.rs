// Valid Rust refused: inside a macro call that `#[cfg(test)]` leaves out only the brackets must match. From fuzz, hunt 52472128880.
#[cfg(test)]
mod tests {
    #[test]
    fn sizes() { assert_eq!(( if )() ()) }
}
fn main() {}
