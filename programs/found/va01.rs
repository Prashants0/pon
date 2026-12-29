// Wrong accept: Pon exposes 5 unstable std::io::ErrorKind variants (InputOutputError, TooManyOpenFiles, InProgress, FilesystemLoop, Uncategorized) as pub enum variants in io.pon.
// rustc --edition 2024 refuses with E0658; pon accepts and runs in both debug and --release.
use std::io::ErrorKind;
fn main() {
    let ks = [
        ErrorKind::InputOutputError,
        ErrorKind::TooManyOpenFiles,
        ErrorKind::InProgress,
        ErrorKind::FilesystemLoop,
        ErrorKind::Uncategorized,
    ];
    println!("{:?}", ks);
}
