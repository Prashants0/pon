#[test] fn slow() {
    std::fs::write("here", "1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(600));
}
