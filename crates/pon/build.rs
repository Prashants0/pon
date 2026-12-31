use std::path::PathBuf;

fn main() {
    // On Windows, the first thread has less room than elsewhere.
    std::thread::Builder::new().stack_size(8 << 20).spawn(library).expect("a thread").join().expect("the library");
}

fn library() {
    for file in ["std.pon", "collections.pon", "process.pon", "io.pon", "time.pon", "fs.pon", "sys_darwin.pon", "sys_linux.pon", "unix.pon", "sys_windows.pon", "windows.pon", "extras.pon", "shared.pon", "atomic.pon", "library.pon", "sort.pon", "tables.txt", "pre/copies.txt"] {
        println!("cargo:rerun-if-changed=../pon_front/src/{file}");
    }
    // Validate prepared code without hashing the library at compiler startup.
    println!("cargo:rustc-env=PON_PRE_VERSION={}", pon_front::pre::source_hash());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("pre_lib.bin");
    // The build dependency generates the host library. When cross-compiling
    // Pon itself, let the executable load its own target library on demand.
    if std::env::var_os("HOST") != std::env::var_os("TARGET") {
        std::fs::write(out, []).expect("write empty pre_lib.bin");
        return;
    }
    match pon_front::pre::generate_checked() {
        Ok(blob) => {
            for (line, name) in pon_front::pre::missing_copy_keys() {
                println!("cargo:warning=pon_front/src/pre/copies.txt:{line}: no library item named `{name}` on this target");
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
