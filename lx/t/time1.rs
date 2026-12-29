use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH}; use std::collections::{HashMap, HashSet};
fn main() {
    let i = Instant::now(); std::thread::sleep(Duration::from_millis(30)); let d = i.elapsed(); println!("{}", d >= Duration::from_millis(30) && d < Duration::from_millis(500));
    std::fs::write("f", "1").unwrap(); let m = std::fs::metadata("f").unwrap().modified().unwrap(); let now = SystemTime::now(); println!("{}", now.duration_since(m).map_or_else(|e| e.duration(), |d| d) < Duration::from_secs(2)); println!("{}", now.duration_since(UNIX_EPOCH).unwrap().as_secs() > 1_700_000_000);
    std::process::Command::new("touch").args(["-d", "1960-01-02 03:04:05.123456789 UTC", "f"]).status().unwrap(); let m = std::fs::metadata("f").unwrap().modified().unwrap(); println!("{:?}", m.duration_since(UNIX_EPOCH).map_err(|e| e.duration())); std::process::Command::new("touch").args(["-d", "2100-01-02 03:04:05.000000001 UTC", "f"]).status().unwrap(); println!("{:?}", std::fs::metadata("f").unwrap().modified().unwrap().duration_since(UNIX_EPOCH)); println!("{:?}", std::fs::metadata("f").unwrap().modified().unwrap());
    let h: HashMap<u32, u32> = (0..50).map(|x| (x, x)).collect(); let s: HashSet<String> = h.keys().map(|k| k.to_string()).collect(); println!("{} {}", h.len(), s.len()); let o: Vec<String> = h.keys().map(|k| k.to_string()).collect(); std::fs::write(std::env::args().nth(1).unwrap(), o.join(" ")).unwrap();
    std::thread::sleep(Duration::ZERO); println!("end");
}
