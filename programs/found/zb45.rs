// 5d7d86ac1. rustc 1.100.1 prints Utf8Chunks { source: "A\xF5\xFF" }.
// Tovi reports not-printable. std.tovi:330 Utf8Chunks needs custom Debug
// that shows its remaining bytes as escaped text, including invalid bytes.
fn main() {
    let v = vec![65u8, 245, 255];
    println!("{:?}", v.utf8_chunks());
}
