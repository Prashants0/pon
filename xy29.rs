#[test]
fn t() {
    assert!(!std::path::Path::new("ran").exists(), "ran twice");
    std::fs::write("ran", "1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
}
