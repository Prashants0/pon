// Valid Rust refused: what `#[cfg(test)]` leaves out is still checked for types. From fuzz, hunt 52472128880.
#[cfg(test)]
mod tests {
    fn one() -> i32 { 1 as () }
}
fn main() {}
