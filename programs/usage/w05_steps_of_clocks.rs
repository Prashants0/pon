// Clocks count in the steps of the system.
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let steps = [0, 1, 99, 100, 101, 149, 199, 200, 1_000, 999_999_999, 1_000_000_000, 11_644_473_600_000_000_000];
    for n in steps {
        let d = Duration::from_nanos(n);
        println!("{:?} {:?}", (UNIX_EPOCH + d).duration_since(UNIX_EPOCH), UNIX_EPOCH.checked_sub(d).map(|t| UNIX_EPOCH.duration_since(t)));
        println!("{:?} {:?}", UNIX_EPOCH.checked_add(d), UNIX_EPOCH.checked_sub(d));
        let t = UNIX_EPOCH + Duration::from_nanos(123_456_789);
        println!("{:?} {:?} {:?}", t + d - d == t, (t + d).duration_since(t), t.duration_since(t + d));
    }
    for s in [11_644_473_600, 11_644_473_601, 910_692_730_085, 910_692_730_086, 922_337_203_685, i64::MAX as u64, u64::MAX] {
        for n in [0, 477_580_700, 477_580_800, 999_999_999] {
            let d = Duration::new(s, n);
            println!("{} {} {:?} {:?}", s, n, UNIX_EPOCH.checked_add(d), UNIX_EPOCH.checked_sub(d));
        }
    }
    let now = SystemTime::now();
    println!("{:?}", (now + Duration::from_nanos(150)).duration_since(now));
    let start = Instant::now();
    println!("{:?} {:?}", (start + Duration::from_nanos(1)) - start, start.checked_add(Duration::MAX).is_none());
    println!("{:?} {:?}", start.checked_sub(Duration::from_secs(1 << 40)).is_none(), start.checked_add(Duration::from_secs(1 << 40)).is_some());
    // Steps of 100 ns are usual. Rust goes back 146 years and the time since the computer was started.
    for n in [0, 1, 99, 100, 1_000_000] { println!("{:?}", start.checked_duration_since(start + Duration::from_nanos(n)).is_some()); }
    for y in [100, 146, 150, 500] { println!("{y} {:?}", start.checked_sub(Duration::from_secs(y * 365 * 86_400)).is_some()); }
    for ms in [0, 1, 2, 5, 20] {
        let d = Duration::from_millis(ms);
        let start = Instant::now();
        std::thread::sleep(d);
        println!("{}", start.elapsed() >= d);
    }
}
