// Clocks, sleep and variables of the environment.
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let day = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    // Between 2025 and 2100
    println!("{}", (1_735_689_600..4_102_444_800).contains(&day.as_secs()));
    let start = Instant::now();
    std::thread::sleep(Duration::from_millis(30));
    std::thread::sleep(Duration::from_micros(1));
    let took = start.elapsed();
    println!("{} {}", took >= Duration::from_millis(30), took < Duration::from_secs(20));
    let mut last = Instant::now();
    let mut back = 0;
    for _ in 0..10_000 {
        let now = Instant::now();
        if now < last {
            back += 1;
        }
        last = now;
    }
    println!("went back {back} times");
    println!("{:?}", std::env::var("TOVI_SURELY_NOT_THERE"));
    println!("{}", std::env::var("PATH").is_ok_and(|p| !p.is_empty()));
    println!("{}", std::env::vars().any(|(k, _)| k.eq_ignore_ascii_case("path")));
    eprintln!("to stderr: {:>8.3}|{:<5}|{:e}", 2.0005f64, 7, 1234.5f64);
    let zero = std::env::args().count() - 1;
    println!("the last line comes before the panic");
    println!("{}", 10 / zero);
}
