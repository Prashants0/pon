use std::path::PathBuf;

fn main() {
    // On Windows, the first thread has less room than elsewhere.
    std::thread::Builder::new().stack_size(8 << 20).spawn(library).expect("a thread").join().expect("the library");
}

fn library() {
    for file in ["std.pon", "collections.pon", "process.pon", "io.pon", "time.pon", "fs.pon", "sys_darwin.pon", "sys_linux.pon", "unix.pon", "sys_windows.pon", "windows.pon", "extras.pon", "shared.pon", "atomic.pon", "library.pon", "sort.pon", "tables.txt"] {
        println!("cargo:rerun-if-changed=../pon_front/src/{file}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("pre_lib.bin");
    match pon_front::pre::generate_checked() {
        Ok(blob) => {
            if std::fs::read(&out).ok().as_deref() != Some(&blob[..]) {
                std::fs::write(&out, &blob).expect("write pre_lib.bin");
            }
        }
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(1);
        }
    }
}
