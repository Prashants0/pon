use std::path::PathBuf;

fn main() {
    // On Windows, the first thread has less room than elsewhere.
    std::thread::Builder::new().stack_size(8 << 20).spawn(library).expect("a thread").join().expect("the library");
}

fn library() {
    for file in ["std.tovi", "collections.tovi", "process.tovi", "io.tovi", "time.tovi", "fs.tovi", "sys_darwin.tovi", "sys_linux.tovi", "unix.tovi", "sys_windows.tovi", "windows.tovi", "extras.tovi", "shared.tovi", "atomic.tovi", "library.tovi", "sort.tovi", "tables.txt", "pre/copies.txt"] {
        println!("cargo:rerun-if-changed=../tovi_front/src/{file}");
    }
    // Validate prepared code without hashing the library at compiler startup.
    println!("cargo:rustc-env=TOVI_PRE_VERSION={}", tovi_front::pre::source_hash());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("pre_lib.bin");
    // The build dependency generates the host library. When cross-compiling
    // Tovi itself, let the executable load its own target library on demand.
    if std::env::var_os("HOST") != std::env::var_os("TARGET") {
        std::fs::write(out, []).expect("write empty pre_lib.bin");
        return;
    }
    match tovi_front::pre::generate_checked() {
        Ok(blob) => {
            for (line, name) in tovi_front::pre::missing_copy_keys() {
                println!("cargo:warning=tovi_front/src/pre/copies.txt:{line}: no library item named `{name}` on this target");
            }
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
