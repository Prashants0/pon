fn main() { if std::env::args().count() > 5 { println!("{:?}", std::process::Command::new("true").current_dir("/").status()); } }
