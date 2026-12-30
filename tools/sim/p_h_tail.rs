use std::io::{Cursor, Read, Seek, SeekFrom};
fn main() -> std::io::Result<()> {
    let mut text = String::new();
    for i in 0..1500u32 { text.push_str("08:00:55 INFO cache: request "); text.push_str(&i.to_string()); text.push_str(" done in 55 ms\n"); }
    let mode = std::env::args().nth(1).unwrap_or_default();
    let mut total = 0usize;
    for _ in 0..5 {
        let mut file = Cursor::new(text.as_bytes());
        let mut position = file.seek(SeekFrom::End(0))?;
        let mut collected: Vec<u8> = Vec::new();
        let count = 100_000;
        while position > 0 && (mode == "nocount" || collected.iter().filter(|&&b| b == b'\n').count() <= count) {
            let step = 256.min(position);
            position -= step;
            file.seek(SeekFrom::Start(position))?;
            let mut block = vec![0; step as usize];
            file.read_exact(&mut block)?;
            if mode != "noextend" { block.extend_from_slice(&collected); }
            collected = block;
        }
        if mode == "loop" { total += collected.len(); continue; }
        let text = String::from_utf8_lossy(&collected);
        if mode == "lossy" { total += text.len(); continue; }
        let lines: Vec<&str> = text.lines().collect();
        if mode == "lines" { total += lines.len(); continue; }
        let out: Vec<String> = lines[lines.len().saturating_sub(count)..].iter().map(|l| l.to_string()).collect();
        total += out.len();
    }
    println!("{total}");
    Ok(())
}
