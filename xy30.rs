#[test]
#[should_panic(expected="red")]
fn a() { panic!("red"); }
#[test] fn slow() { std::fs::write("started", "1").unwrap(); std::thread::sleep(std::time::Duration::from_millis(1700)); }
