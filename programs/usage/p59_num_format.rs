fn format_thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        out.push('-');
    }
    out.chars().rev().collect()
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

fn main() {
    let nums = [0i64, 42, -7, 255, 1_048_576, -98_765_432];
    for n in nums {
        println!(
            "dec={:<12} sign={:+12} zero={:010} commas={:>14}",
            n,
            n,
            n,
            format_thousands(n)
        );
    }

    let uvals = [0u32, 15, 255, 4096, 0xDEAD_BEEF];
    for u in uvals {
        println!(
            "hex={u:#010x} HEX={u:08X} oct={u:#o} bin={u:016b} bits={}",
            u.count_ones()
        );
    }

    let floats = [0.0f64, 3.1415926535, -0.00012345, 1234567.89, 1e-9];
    for f in floats {
        println!(
            "fixed={f:>12.4} sci={f:+.3e} SCI={f:.2E} width_prec={f:>10.*}",
            2
        );
    }

    for sz in [512u64, 1024, 1536, 1_500_000, 3_221_225_472] {
        println!("size({sz}) = {}", format_bytes(sz));
    }

    // Alignment and fill characters
    println!("left   |{:<10}|", 42);
    println!("right  |{:>10}|", 42);
    println!("center |{:^10}|", 42);
    println!("fill   |{:*^10}|", 42);
    println!("fill0  |{:+010}|", 42);
    println!("fill0- |{:+010}|", -42);
}
